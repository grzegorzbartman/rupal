//! Controller dispatch for HTML routes and the HTML exception pages
//! (`DefaultExceptionHtmlSubscriber`): the main content of a Rust controller
//! ([`rupal_page::Controller`] plugins) rendered as a full page by
//! rupal-page.

use std::path::Path;
use std::sync::Arc;

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rupal_page::{
    ModuleInfo, PageAccount, PageConfig, PageContext, PageError, PageRequest, PageSite,
    PageSiteInput,
};
use rupal_php_compat::Value;
use rupal_session::{AccountInterface, UserSession};

use crate::HttpSite;
use crate::access::Permissions;

/// The controller of `_entity_view` routes (`EntityRouteEnhancer`).
const ENTITY_VIEW_CONTROLLER: &str =
    "\\Drupal\\Core\\Entity\\Controller\\EntityViewController::view";

/// Boots the page assembly for the site's default theme.
pub(crate) async fn boot(
    storage: &rupal_config::DatabaseStorage<'_>,
    ext: &rupal_kernel::CoreExtension,
    site_root: &Path,
    routes: &crate::routes::RouteTable,
) -> Result<PageSite, String> {
    let theme = storage
        .read("", "system.theme")
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.get("default").and_then(Value::as_str).map(str::to_owned))
        .ok_or("no system.theme:default")?;
    boot_theme(theme, ext, site_root, routes)
}

/// Boots the page assembly for the admin theme (`system.theme:admin`) when
/// it is set, installed and not the default theme (`AdminNegotiator`; demo_umami: `umami` and
/// `default_admin`). `Ok(None)` otherwise.
///
/// # Errors
///
/// Config errors and boot errors of the admin theme.
pub(crate) async fn boot_admin(
    storage: &rupal_config::DatabaseStorage<'_>,
    ext: &rupal_kernel::CoreExtension,
    site_root: &Path,
    routes: &crate::routes::RouteTable,
) -> Result<Option<PageSite>, String> {
    let Some(config) = storage
        .read("", "system.theme")
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let get = |k: &str| config.get(k).and_then(Value::as_str).unwrap_or_default();
    let (admin, default) = (get("admin"), get("default"));
    if admin.is_empty() || admin == default || !ext.themes().iter().any(|(n, _)| n == admin) {
        return Ok(None);
    }
    boot_theme(admin.to_owned(), ext, site_root, routes).map(Some)
}

fn boot_theme(
    theme: String,
    ext: &rupal_kernel::CoreExtension,
    site_root: &Path,
    routes: &crate::routes::RouteTable,
) -> Result<PageSite, String> {
    // Without a Drupal docroot only a Rupal theme
    // renders: its templates and assets are Rupal's own, the definitions are
    // declared. Without the `drupal-themes` feature
    // `PageSite::boot` refuses every other theme.
    #[cfg(feature = "drupal-themes")]
    if site_root.as_os_str().is_empty() && rupal_template::theme(&theme).is_none() {
        return Err(format!(
            "no docroot (theme {theme} is not a Rupal theme; `rupal theme:enable rupal_admin`)"
        ));
    }
    let modules = ext
        .modules()
        .iter()
        .map(|(name, weight)| ModuleInfo {
            name: name.clone(),
            path: rupal_page::site::extension_path(name).unwrap_or_default(),
            weight: *weight,
        })
        .collect();
    PageSite::boot(PageSiteInput {
        site_root: site_root.to_path_buf(),
        modules,
        theme,
        installed_themes: ext.themes().iter().map(|(n, _)| n.clone()).collect(),
        routes: Arc::new(routes.router().provider().clone()),
    })
    .map_err(|e| e.to_string())
}

/// What the page needs from the main request.
#[derive(Clone)]
pub(crate) struct MainRequest<'a> {
    /// The path info (`/admin`).
    pub path: &'a str,
    /// The query string pairs.
    pub query: Vec<(String, String)>,
    /// The matched route, if any.
    pub route: Option<&'a str>,
    /// The raw parameters of the matched route.
    pub raw: rupal_php_compat::PhpArray,
    /// The session (the messenger's flash bag).
    pub session: Option<Arc<rupal_session::Session>>,
    /// The host.
    pub host: &'a str,
    /// The `Host` header (`getHttpHost()`: with the port).
    pub http_host: String,
    /// The raw route parameters (`node` => `1`).
    pub raw_parameters: Vec<(String, String)>,
    /// Session cookie presence and the kill switch (page caches).
    pub cache: crate::page_cache::CacheRequest,
    /// The negotiated languages.
    pub language: rupal_page::language::PageLanguage,
    /// `Request::getPathInfo()` before the inbound path processors.
    pub path_info: String,
    /// `QUERY_STRING` as the client sent it (`Request::getUri()`; the path
    /// processors' `file` parameter is not in it).
    pub query_string: String,
    /// The path of a sub-request that renders this page for the main
    /// request (`CommentController::commentPermalink()`: `/node/1` for
    /// `/comment/3`): the redirect destination and BigPipe's sub-request
    /// check use it; `currentPath` stays the main request's.
    pub sub_request_path: Option<String>,
    /// Query values a controller set on the main request with
    /// `$request->query->set()` (typed: `commentPermalink()` sets `page` to
    /// a number): `currentQuery` of `drupalSettings` shows them so.
    pub query_set: Vec<(String, rupal_php_compat::Value)>,
    /// The published path aliases (`None`: `path_alias` is off).
    pub aliases: Option<Arc<rupal_page::path_alias::AliasMap>>,
    /// `PathMatcher::isFrontPage()` input: the processed path is
    /// `system.site:page.front` (`/` and `/node` on a `/node` front page).
    pub is_front: bool,
}

/// Config objects every page reads.
const PAGE_CONFIG: [&str; 13] = [
    "system.site",
    "node.settings",
    "navigation.settings",
    "navigation.block_layout",
    "system.theme",
    "system.theme.global",
    "system.performance",
    "system.date",
    "system.file",
    "image.settings",
    "user.settings",
    "filter.settings",
    // `CommentManager::forbiddenMessage()`: may authenticated users post
    // comments (the "Log in to post comments" link of anonymous visitors).
    "user.role.authenticated",
];

/// Config prefixes the entity view pages read (view displays, view modes,
/// fields, bundles, text formats, image styles, date formats).
const ENTITY_VIEW_CONFIG_PREFIXES: [&str; 16] = [
    "block_content.type.",
    "core.entity_form_display.",
    "editor.editor.",
    "core.entity_view_display.",
    "core.entity_view_mode.",
    "core.date_format.",
    "core.base_field_override.",
    "field.field.",
    "field.storage.",
    "filter.format.",
    "image.style.",
    "media.type.",
    "node.type.",
    "responsive_image.styles.",
    "taxonomy.vocabulary.",
    // The workflows (moderation, the workflows admin UI).
    "workflows.workflow.",
];

async fn load_config(site: &HttpSite, theme: &str) -> Result<PageConfig, String> {
    // `config.storage` (CachedStorage): the names of
    // all prefixes in one query, the objects in one `cache_config` query.
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let mut config = PageConfig::default();
    let mut names: Vec<String> = PAGE_CONFIG.iter().map(|s| (*s).to_owned()).collect();
    names.push(format!("{theme}.settings"));
    // The settings of the other installed themes (the admin theme's are
    // read below; with the request's config memo, `rupal_config::ConfigMemo`,
    // a later read of them costs no statement), and the config that every
    // page reads later (automated cron's terminate check).
    names.extend(site.themes.iter().map(|t| format!("{t}.settings")));
    names.push("automated_cron.settings".to_owned());
    names.sort();
    names.dedup();
    // `system.menu.`: the `system_menu_block` derivatives of placed blocks.
    let mut prefixes = vec!["block.block.", "language.", "system.menu."];
    prefixes.extend(ENTITY_VIEW_CONFIG_PREFIXES);
    names.extend(
        storage
            .list_all_prefixes("", &prefixes)
            .await
            .map_err(|e| e.to_string())?,
    );
    for (name, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if let Value::Array(data) = data {
            config.objects.insert(name, data);
        }
    }
    // The views of the placed `views_block:<view>-<display>` blocks (the
    // block plugin reads its display's cache metadata and access).
    let mut views: Vec<String> = config
        .with_prefix("block.block.")
        .filter_map(|(_, b)| {
            let plugin = b.get("plugin").and_then(Value::as_str)?;
            let (view, _) = plugin.strip_prefix("views_block:")?.split_once('-')?;
            Some(format!("views.view.{view}"))
        })
        .collect();
    // The views of `views_view:views.<view>.<display>` menu links: their
    // title is the display's `menu.title` in the interface language
    // (`ViewsMenuLink::getTitle()`, `system_menu_block`).
    if let Ok(rows) = site
        .conn
        .fetch_all(
            "SELECT [id] FROM {menu_tree} WHERE [provider] = 'views'",
            &rupal_database::Args::new(),
        )
        .await
    {
        for row in rows {
            if let Some(id) = row.get("id").and_then(|v| v.to_php_string())
                && let Some(view) = id
                    .strip_prefix("views_view:views.")
                    .and_then(|r| r.split_once('.'))
                    .map(|(v, _)| v)
            {
                views.push(format!("views.view.{view}"));
            }
        }
    }
    // The views that the active theme embeds (umami's related recipes).
    if theme == rupal_page::umami::THEME {
        for view in rupal_page::umami::EMBEDDED_VIEWS {
            views.push(format!("views.view.{view}"));
        }
    }
    views.sort();
    views.dedup();
    if !views.is_empty() {
        for (name, data) in storage
            .read_multiple("", &views)
            .await
            .map_err(|e| e.to_string())?
        {
            if let Value::Array(data) = data {
                config.objects.insert(name, data);
            }
        }
    }
    let admin = config
        .value("system.theme", &["admin"])
        .and_then(Value::as_str)
        .map(|a| format!("{a}.settings"));
    if let Some(name) = admin.filter(|n| !config.objects.contains_key(n))
        && let Some(Value::Array(data)) =
            storage.read("", &name).await.map_err(|e| e.to_string())?
    {
        config.objects.insert(name, data);
    }
    let state = rupal_keyvalue::State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
        Arc::clone(&site.conn),
        "state",
    )));
    let keys = [
        "asset.css_js_query_string".to_owned(),
        rupal_keyvalue::private_key::PRIVATE_KEY_STATE.to_owned(),
    ];
    let mut values = state
        .get_multiple(&keys)
        .await
        .map_err(|e| e.to_string())?
        .into_iter();
    let mut string = |default: &str| match values.next().and_then(|(_, v)| v) {
        Some(serde_json::Value::String(s)) => s,
        _ => default.to_owned(),
    };
    config.asset_query_string = string("0");
    config.private_key = string("");
    config.hash_salt = site.settings.hash_salt.clone();
    config.assets_url = crate::static_files::assets_url(&site.settings);
    if config.private_key.is_empty() || config.private_key == "0" {
        // `PrivateKey::get()`: a site without a key (a fresh install, an
        // imported copy taken before PHP made one) gets a new key stored in
        // State, as PHP does; `itok` and CSRF tokens never use an empty key.
        config.private_key = rupal_keyvalue::private_key::PrivateKey::new(Arc::new(state))
            .get()
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(config)
}

/// Messenger messages as template values (`Markup` objects or strings).
fn rupal_form_messages(
    all: rupal_session::messenger::Messages,
) -> Vec<(String, Vec<rupal_php_compat::Value>)> {
    all.into_iter()
        .map(|(k, l)| {
            let values = l
                .into_iter()
                .map(|m| match m {
                    rupal_session::messenger::Message::Markup(s) => {
                        rupal_render::markup::markup_value(&s)
                    }
                    rupal_session::messenger::Message::Plain(s) => Value::str(&s),
                })
                .collect();
            (k, values)
        })
        .collect()
}

/// The menu system of the request: `menu_tree` rows, access, definitions.
/// `_entity_access` of the local tasks of a node route (view, edit,
/// delete, revisions), computed before rendering: the menu access checker
/// is synchronous.
async fn node_operations_access(
    site: &HttpSite,
    account: &UserSession,
    permissions: &Permissions,
    raw: &rupal_php_compat::PhpArray,
) -> Vec<(String, String, String, crate::access::AccessResult)> {
    let mut out = Vec::new();
    // Config entities of the node type and Field UI pages.
    for (entity_type, ops) in [
        ("node_type", &["update", "delete"][..]),
        ("field_config", &["update", "delete"][..]),
        ("block_content_type", &["update", "delete"][..]),
    ] {
        let Some(id) = raw.get(entity_type).map(crate::access::php_text) else {
            continue;
        };
        for op in ops {
            if let Ok(Some(r)) =
                crate::pipeline::config_entity_access_for(site, entity_type, op, raw, permissions)
                    .await
            {
                out.push((entity_type.to_owned(), id.clone(), (*op).to_owned(), r));
            }
        }
    }
    // The user tabs (view, edit, cancel) of user pages.
    if let Some(uid) = raw.get("user").map(crate::access::php_text) {
        for op in ["view", "update", "delete"] {
            if let Ok(Some(r)) =
                crate::pipeline::user_access_for(site, op, raw, account, permissions).await
            {
                out.push(("user".to_owned(), uid.clone(), op.to_owned(), r));
            }
        }
    }
    // The tabs of a content block (edit, delete, revisions; "view": the
    // `_entity_access` of its translations overview).
    if let Some(id) = raw.get("block_content").map(crate::access::php_text) {
        for op in ["view", "update", "delete", "view all revisions"] {
            if let Ok(Some(r)) =
                crate::pipeline::content_entity_access_for(site, "block_content", op, raw, account)
                    .await
            {
                out.push(("block_content".to_owned(), id.clone(), op.to_owned(), r));
            }
        }
    }
    // The term tabs (view, edit, delete, revisions; modules/taxonomy).
    if let Some(tid) = raw.get("taxonomy_term").map(crate::access::php_text) {
        for op in ["view", "update", "delete", "view all revisions"] {
            if let Ok(Some(r)) =
                crate::pipeline::content_entity_access_for(site, "taxonomy_term", op, raw, account)
                    .await
            {
                out.push(("taxonomy_term".to_owned(), tid.clone(), op.to_owned(), r));
            }
        }
    }
    // The media tabs (edit = canonical, delete, revisions; modules/media).
    if let Some(mid) = raw.get("media").map(crate::access::php_text) {
        for op in ["view", "update", "delete", "view all revisions"] {
            if let Ok(Some(r)) =
                crate::pipeline::content_entity_access_for(site, "media", op, raw, account).await
            {
                out.push(("media".to_owned(), mid.clone(), op.to_owned(), r));
            }
        }
    }
    // The comment tabs (view, edit, delete; modules/comment).
    if let Some(cid) = raw.get("comment").map(crate::access::php_text) {
        for op in ["view", "update", "delete"] {
            if let Ok(Some(r)) =
                crate::pipeline::content_entity_access_for(site, "comment", op, raw, account).await
            {
                out.push(("comment".to_owned(), cid.clone(), op.to_owned(), r));
            }
        }
    }
    // The "Latest version" tabs of content_moderation.
    if site.module_enabled("content_moderation") {
        for entity_type in ["node", "taxonomy_term", "block_content"] {
            if let Some(id) = raw.get(entity_type).map(crate::access::php_text)
                && let Ok(Some(r)) = crate::pipeline::content_entity_access_for(
                    site,
                    entity_type,
                    crate::access::LATEST_VERSION,
                    raw,
                    account,
                )
                .await
            {
                out.push((
                    entity_type.to_owned(),
                    id,
                    crate::access::LATEST_VERSION.to_owned(),
                    r,
                ));
            }
        }
    }
    // The layout builder routes of the request's section storage (the
    // parent paths of the breadcrumb: `layout_builder.configure_section`
    // without its optional `plugin_id`; the defaults layout page above its
    // discard-changes page, whose storage comes from `node_type` and
    // `view_mode_name`).
    let kind = raw
        .get("section_storage_type")
        .map(crate::access::php_text)
        .filter(|k| !k.is_empty())
        .or_else(|| {
            (raw.get("node_type").is_some() && raw.get("view_mode_name").is_some())
                .then(|| "defaults".to_owned())
        });
    if site.module_enabled("layout_builder")
        && let Some(kind) = kind
        && let Some(key) = crate::menu::section_storage_key(Some(&kind), raw)
        && let Some(r) = layout_builder_access_for(site, permissions, &kind, raw).await
    {
        out.push((
            "section_storage".to_owned(),
            key,
            crate::access::LAYOUT_BUILDER_OVERRIDES.to_owned(),
            r,
        ));
    }
    // The "Translate" tab of the other content entities (menu links, terms,
    // users, ...): neutral while their bundle is not translatable.
    out.extend(
        crate::content_translation::overview_others_for_page(site, raw, account, permissions).await,
    );
    let Some(nid) = raw.get("node").map(crate::access::php_text) else {
        return out;
    };
    for op in ["view", "update", "delete", "view all revisions"] {
        let mut params = rupal_php_compat::PhpArray::new();
        params.insert("node", rupal_php_compat::Value::str(&nid));
        if let Ok(Some(r)) = crate::pipeline::node_access_for(site, op, &params, account).await {
            out.push(("node".to_owned(), nid.clone(), op.to_owned(), r));
        }
    }
    if let Some(r) =
        crate::content_translation::overview_for_page(site, &nid, account, permissions).await
    {
        out.push((
            "node".to_owned(),
            nid.clone(),
            crate::content_translation::OVERVIEW.to_owned(),
            r,
        ));
    }
    if site.module_enabled("layout_builder")
        && let Some(r) = layout_builder_overrides_access(site, permissions, &nid).await
    {
        out.push((
            "node".to_owned(),
            nid.clone(),
            crate::access::LAYOUT_BUILDER_OVERRIDES.to_owned(),
            r,
        ));
    }
    out
}

/// `LayoutBuilderAccessCheck` of a route:
/// the section storage from the `{section_storage_type}` and
/// `{section_storage}` path parameters (`overrides` + `node.1`,
/// `defaults` + `node.article.default`) or from the route defaults of the
/// layout pages (`node`; `node_type` + `view_mode_name`). Storages of other
/// entity types: `None` (not implemented).
pub(crate) async fn layout_builder_access(
    site: &HttpSite,
    permissions: &Permissions,
    route: &rupal_routing::Route,
    raw: &rupal_php_compat::PhpArray,
) -> Option<crate::access::AccessResult> {
    let kind = raw
        .get("section_storage_type")
        .map(crate::access::php_text)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            route
                .default("section_storage_type")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })?;
    layout_builder_access_for(site, permissions, &kind, raw).await
}

/// [`layout_builder_access`] of a storage type (`overrides`, `defaults`).
async fn layout_builder_access_for(
    site: &HttpSite,
    permissions: &Permissions,
    kind: &str,
    raw: &rupal_php_compat::PhpArray,
) -> Option<crate::access::AccessResult> {
    let text = |k: &str| {
        raw.get(k)
            .map(crate::access::php_text)
            .filter(|s| !s.is_empty())
    };
    match kind {
        "overrides" => {
            let nid = match text("section_storage") {
                Some(id) => match id.split_once('.') {
                    Some(("node", n)) => n.to_owned(),
                    _ => return None,
                },
                None => text("node")?,
            };
            layout_builder_overrides_access(site, permissions, &nid).await
        }
        "defaults" => {
            let (bundle, mode) = match text("section_storage") {
                Some(id) => {
                    let mut p = id.splitn(3, '.');
                    if p.next() != Some("node") {
                        return None;
                    }
                    (p.next()?.to_owned(), p.next()?.to_owned())
                }
                None => (text("node_type")?, text("view_mode_name")?),
            };
            let storage = rupal_config::DatabaseStorage::cached(&site.conn);
            let name = format!("core.entity_view_display.node.{bundle}.{mode}");
            let data = storage.read("", &name).await.ok().flatten();
            // DefaultsSectionStorage::access(): isLayoutBuilderEnabled(); a
            // missing display is a 404 of the param converter (the
            // controller answers it).
            let enabled = data.as_ref().is_none_or(|d| {
                d.get("third_party_settings")
                    .and_then(|t| t.get("layout_builder"))
                    .and_then(|lb| lb.get("enabled"))
                    .is_some_and(crate::access::php_truthy)
            });
            Some(crate::access::AccessResult::allowed_if(
                permissions.has("configure any layout") && enabled,
            ))
        }
        // NavigationSectionStorage (`handles_permission_check`): `configure
        // navigation layout` only.
        "navigation" => Some(crate::access::AccessResult::allowed_if(
            permissions.has("configure navigation layout"),
        )),
        _ => None,
    }
}

/// `LayoutBuilderAccessCheck` for the `overrides` section storage of a
/// node (the "Layout" local task): `configure any
/// layout` (the check's global permission, which also satisfies
/// `OverridesSectionStorage::access()`), and the bundle's default display
/// (`full`, else `default`) has Layout Builder enabled and overridable.
pub(crate) async fn layout_builder_overrides_access(
    site: &HttpSite,
    permissions: &Permissions,
    nid: &str,
) -> Option<crate::access::AccessResult> {
    let nid = nid.parse::<i64>().unwrap_or(-1);
    let bundle = match rupal_entity::memory_cache::field_value("node", nid, "type", "target_id") {
        Some(v) => v,
        None => site
            .conn
            .fetch_field(
                "SELECT [type] FROM {node} WHERE [nid] = :nid",
                &rupal_database::args![":nid" => nid],
            )
            .await
            .ok()
            .flatten()?,
    }
    .to_php_string()?;
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let mut display = None;
    for mode in ["full", "default"] {
        let name = format!("core.entity_view_display.node.{bundle}.{mode}");
        if let Ok(Some(data)) = storage.read("", &name).await
            && (mode == "default" || data.get("status").is_some_and(crate::access::php_truthy))
        {
            display = Some(data);
            break;
        }
    }
    let flag = |key: &str| {
        display
            .as_ref()
            .and_then(|d| d.get("third_party_settings"))
            .and_then(|t| t.get("layout_builder"))
            .and_then(|lb| lb.get(key))
            .is_some_and(crate::access::php_truthy)
    };
    Some(crate::access::AccessResult::allowed_if(
        permissions.has("configure any layout") && flag("enabled") && flag("allow_custom"),
    ))
}

/// The route parameters of the groups of the contextual IDs posted to
/// `contextual.render` (`group:route parameters:metadata`, `|` between
/// groups; at most 100 IDs), for the entity access of their links.
fn contextual_ids(
    route: &str,
    post: &rupal_php_compat::PhpArray,
) -> Vec<rupal_php_compat::PhpArray> {
    if route != "contextual.render" {
        return Vec::new();
    }
    let ids: Vec<String> = match post.get("ids") {
        Some(rupal_php_compat::Value::Array(a)) => {
            a.iter().map(|(_, v)| crate::access::php_text(v)).collect()
        }
        Some(v) => vec![crate::access::php_text(v)],
        None => Vec::new(),
    };
    let mut out: Vec<rupal_php_compat::PhpArray> = Vec::new();
    for id in ids.iter().take(100) {
        for part in id.split('|') {
            let params = rupal_component::php::parse_str(
                part.split(':').nth(1).unwrap_or_default().as_bytes(),
            );
            if !params.is_empty() && !out.contains(&params) {
                out.push(params);
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn menu_context(
    site: &HttpSite,
    page_site: &PageSite,
    account: &UserSession,
    permissions: &Permissions,
    raw: &rupal_php_compat::PhpArray,
    route: &str,
    content_langcode: &str,
    breadcrumb_path: &str,
    contextual: &[rupal_php_compat::PhpArray],
) -> Result<Option<Arc<rupal_page::MenuContext>>, PageError> {
    let Some(defs) = site.menu.as_ref() else {
        return Ok(None);
    };
    // No menu_tree table (test sites): no menu context; menu blocks are
    // then not implemented.
    let Ok(rows) = rupal_menu::links::load_rows(&site.conn).await else {
        return Ok(None);
    };
    // `_entity_access: node.view` of menu links to nodes (the link access
    // check of menu trees and the menu edit form is synchronous).
    let mut entity_access = node_operations_access(site, account, permissions, raw).await;
    // The `_entity_access` of the breadcrumb's parent paths
    // (`PathBasedBreadcrumbBuilder` checks each parent's route access): the
    // entity of a parent is not the page's entity on a 403/404 page
    // (`system.403` has no parameters) or on a page under another entity.
    for (entity_type, id, operation, raw) in
        crate::breadcrumb::parent_entity_routes(site.routes.router(), breadcrumb_path)
    {
        if entity_access
            .iter()
            .any(|(t, i, o, _)| *t == entity_type && *i == id && *o == operation)
        {
            continue;
        }
        let spec = format!("{entity_type}.{operation}");
        if let Ok(Some(r)) =
            crate::pipeline::entity_access_for(site, &spec, &raw, account, permissions).await
        {
            entity_access.push((entity_type, id, operation, r));
        }
    }
    // The precomputed checks of the parent routes whose parameters are not
    // the page's: on a 403/404 page (`system.403` has no parameters) the
    // section storage of `/node/1/layout` above `/node/1/layout/revert`
    // and the translations overview above `/node/1/translations/add`
    // (`_layout_builder_access`, `_access_content_translation_overview`).
    for parent in crate::breadcrumb::parent_raw_parameters(site.routes.router(), breadcrumb_path) {
        let own = parent.iter().all(|(k, v)| {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            key.starts_with('_')
                || raw.get(key.as_str()).map(crate::access::php_text)
                    == Some(crate::access::php_text(v))
        });
        if own {
            continue;
        }
        for entry in node_operations_access(site, account, permissions, &parent).await {
            if !entity_access
                .iter()
                .any(|(t, i, o, _)| *t == entry.0 && *i == entry.1 && *o == entry.2)
            {
                entity_access.push(entry);
            }
        }
    }
    // The `_entity_access` of the other routes of the page's config entity
    // (its local tasks: edit, delete, permissions) for the admin config
    // entity types, whose access checks need the
    // entity (a locked date format, the fallback text format).
    const TAB_TYPES: [&str; 8] = [
        "date_format",
        "user_role",
        "filter_format",
        "image_style",
        "responsive_image_style",
        "comment_type",
        "entity_view_mode",
        "entity_form_mode",
    ];
    let mut tab_specs: Vec<String> = Vec::new();
    for entry in site.routes.router().provider().entries() {
        let Some(spec) = entry.route.requirement("_entity_access") else {
            continue;
        };
        let Some((entity_type, _)) = spec.split_once('.') else {
            continue;
        };
        if TAB_TYPES.contains(&entity_type)
            && raw.get(entity_type).is_some()
            && !tab_specs.iter().any(|s| s == spec)
        {
            tab_specs.push(spec.to_owned());
        }
    }
    for spec in tab_specs {
        let Some((entity_type, operation)) = spec.split_once('.') else {
            continue;
        };
        let Some(id) = raw.get(entity_type).map(crate::access::php_text) else {
            continue;
        };
        if entity_access
            .iter()
            .any(|(t, i, o, _)| t == entity_type && *i == id && o == operation)
        {
            continue;
        }
        if let Ok(Some(r)) =
            crate::pipeline::entity_access_for(site, &spec, raw, account, permissions).await
        {
            entity_access.push((entity_type.to_owned(), id, operation.to_owned(), r));
        }
    }
    // ContextualController::render(): the `_entity_access` of the link
    // routes of the posted contextual IDs (`block_content.update` of a
    // placed content block's "Edit", the term's edit and delete links): the link access check is synchronous.
    for params in contextual {
        for (key, value) in params.iter() {
            let entity_type = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            let id = crate::access::php_text(value);
            let mut specs: Vec<String> = Vec::new();
            for entry in site.routes.router().provider().entries() {
                let Some(spec) = entry.route.requirement("_entity_access") else {
                    continue;
                };
                if spec.split_once('.').is_some_and(|(t, _)| t == entity_type)
                    && !specs.iter().any(|s| s == spec)
                {
                    specs.push(spec.to_owned());
                }
            }
            for spec in specs {
                let Some((_, operation)) = spec.split_once('.') else {
                    continue;
                };
                if entity_access
                    .iter()
                    .any(|(t, i, o, _)| *t == entity_type && *i == id && o == operation)
                {
                    continue;
                }
                if let Ok(Some(r)) =
                    crate::pipeline::entity_access_for(site, &spec, params, account, permissions)
                        .await
                {
                    entity_access.push((entity_type.clone(), id.clone(), operation.to_owned(), r));
                }
            }
        }
    }
    // `_access_content_translation_manage` of the page's node (breadcrumb
    // parents, links).
    let content_translation = match raw.get("node").map(crate::access::php_text) {
        Some(nid) => crate::content_translation::manage_facts(site, &nid, account)
            .await
            .map(|f| (f, content_langcode.to_owned())),
        None => None,
    };
    for r in &rows {
        if r.link.route_name != "entity.node.canonical" {
            continue;
        }
        let Some(nid) = r
            .link
            .route_parameters
            .get("node")
            .map(crate::access::php_text)
        else {
            continue;
        };
        if entity_access
            .iter()
            .any(|(t, i, o, _)| t == "node" && *i == nid && o == "view")
        {
            continue;
        }
        let mut params = rupal_php_compat::PhpArray::new();
        params.insert("node", rupal_php_compat::Value::str(&nid));
        if let Ok(Some(res)) =
            crate::pipeline::node_access_for(site, "view", &params, account).await
        {
            entity_access.push(("node".to_owned(), nid, "view".to_owned(), res));
        }
    }
    // `_entity_create_any_access: node` (node.add_page in the tools menu)
    // and `_entity_create_access: node:{node_type}` (navigation's links).
    let linked: Vec<String> = rows
        .iter()
        .filter(|r| r.link.route_name == "entity.node.add_form")
        .filter_map(|r| {
            r.link
                .route_parameters
                .get("node_type")
                .map(crate::access::php_text)
        })
        .collect();
    let mut create_any = crate::pipeline::node_create_access_all(site, account, &linked)
        .await
        .map_err(PageError::Setup)?;
    // `_entity_create_access: taxonomy_term:{taxonomy_vocabulary}` (the
    // "Add term" action) per vocabulary (modules/taxonomy).
    if let Ok(names) = rupal_config::DatabaseStorage::cached(&site.conn)
        .list_all("", "taxonomy.vocabulary.")
        .await
    {
        let admin = permissions.has("administer taxonomy");
        for name in names {
            let vid = name.trim_start_matches("taxonomy.vocabulary.");
            let allowed = admin || permissions.has(&format!("create terms in {vid}"));
            create_any.push((
                format!("taxonomy_term:{vid}"),
                crate::access::AccessResult::allowed_if(allowed),
            ));
        }
    }
    // `_entity_create_access: media:{media_type}` per media type and
    // `_entity_create_any_access: media` (the "Add media" action).
    if site.module_enabled("media")
        && let Ok(names) = rupal_config::DatabaseStorage::cached(&site.conn)
            .list_all("", "media.type.")
            .await
    {
        let any_bundle = permissions.has("administer media")
            || permissions.has("create media")
            || permissions.has("administer media types");
        let mut any = any_bundle;
        for name in names {
            let bundle = name.trim_start_matches("media.type.");
            let allowed = permissions.has("administer media")
                || permissions.has("create media")
                || permissions.has(&format!("create {bundle} media"));
            any |= allowed;
            create_any.push((
                format!("media:{bundle}"),
                crate::access::AccessResult::allowed_if(allowed),
            ));
        }
        create_any.push((
            "media".to_owned(),
            crate::access::AccessResult::allowed_if(any),
        ));
    }
    // The view and form mode tabs and the "Re-use an existing field"
    // action of the Field UI pages of a bundle (node, block_content,
    // taxonomy_term; user: the account settings pages).
    let field_ui_page = ["node_type", "block_content_type", "taxonomy_vocabulary"]
        .iter()
        .any(|k| raw.contains_key(*k))
        || route == "entity.user.admin_form"
        || route.starts_with("field_ui.")
        || (route.contains("user") && (route.contains("display") || route.contains("field")));
    let (enabled_displays, field_reuse) = if field_ui_page {
        (
            Some(
                crate::pipeline::enabled_displays(site)
                    .await
                    .map_err(PageError::Setup)?,
            ),
            Some(
                crate::pipeline::reusable_field_storages(site)
                    .await
                    .map_err(PageError::Setup)?,
            ),
        )
    } else {
        (None, None)
    };
    // UnapprovedComments::getTitle(): the count of the comment admin tabs
    // (only on the routes of those tabs).
    let unapproved_comments = if matches!(
        route,
        "comment.admin"
            | "comment.admin_approval"
            | "view.comment.page_published"
            | "view.comment.page_unapproved"
    ) {
        unapproved_comment_count(site).await
    } else {
        None
    };
    let storage = Arc::new(
        crate::workspaces::menu_tree_storage(site, rows)
            .await
            .map_err(PageError::Setup)?,
    );
    let routes = page_site.routes();
    Ok(Some(Arc::new(rupal_page::MenuContext {
        unapproved_comments,
        access: Arc::new(
            crate::menu::MenuAccess::new(
                Arc::clone(&routes),
                account,
                permissions,
                Arc::clone(&storage),
                {
                    let mut custom = crate::menu::custom_access(&site.conn)
                        .await
                        .map_err(PageError::Setup)?;
                    // WorkspaceActivateForm::checkAccess() for the page's
                    // workspace.
                    custom.push((
                        crate::workspaces::ACTIVATE_ACCESS.to_owned(),
                        crate::workspaces::activate_access(raw),
                    ));
                    custom
                },
            )
            .with_user_register(
                crate::pipeline::config_value(site, "user.settings", &["register"]).await,
            )
            .with_entity_access(entity_access)
            .with_content_translation(content_translation)
            .with_create_access(create_any)
            .with_ui_themes(Arc::clone(&defs.ui_themes))
            .with_enabled_displays(enabled_displays)
            .with_field_reuse(field_reuse),
        ),
        storage,
        tasks: Arc::clone(&defs.tasks),
        actions: Arc::clone(&defs.actions),
        routes,
        raw_parameters: raw.clone(),
        link: rupal_menu::tree::LinkContext {
            authenticated: account.is_authenticated(),
        },
    })))
}

/// `CommentStorage::getUnapprovedCount()`: unpublished comments in their
/// default translation (`None` without the comment tables).
async fn unapproved_comment_count(site: &HttpSite) -> Option<i64> {
    let rows = site
        .conn
        .fetch_all(
            "SELECT COUNT(*) AS [n] FROM {comment_field_data} [c] WHERE [c].[status] = 0 AND [c].[default_langcode] = 1",
            &rupal_database::Args::new(),
        )
        .await
        .ok()?;
    rows.first()
        .and_then(|r| r.get("n"))
        .and_then(rupal_database::Value::as_i64)
}

/// `AdminRouteSubscriber`: a route is an admin route with the option
/// `_admin_route`, or when its path starts with `/admin`.
fn is_admin_route(site: &HttpSite, route: &str, config: &PageConfig) -> bool {
    let Some(entry) = site.routes.router().provider().route_by_name(route) else {
        return false;
    };
    // NodeAdminRouteSubscriber: `_node_operation_route` routes are admin
    // routes when `node.settings:use_admin_theme` is set.
    if entry
        .route
        .option("_node_operation_route")
        .is_some_and(|v| !rupal_render::markup::php_empty(v))
        && config
            .value("node.settings", &["use_admin_theme"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    {
        return true;
    }
    match entry.route.option("_admin_route") {
        Some(v) => !rupal_render::markup::php_empty(v),
        None => entry.route.path().starts_with("/admin"),
    }
}

/// Renders the main content of `content_route` (the route itself, or the
/// exception route `system.403`/`system.404`) as a full HTML page.
pub(crate) async fn html_page(
    site: &HttpSite,
    account: &UserSession,
    permissions: &Permissions,
    main: MainRequest<'_>,
    content_route: &str,
    status: StatusCode,
    request: Arc<rupal_page::ControllerRequest>,
) -> Result<Response, PageError> {
    let Some(page_site) = site.page.as_ref() else {
        return Err(PageError::NotImplemented(format!(
            "HTML pages: {}",
            site.page_error.as_deref().unwrap_or("no page site")
        )));
    };
    let entry = site
        .routes
        .router()
        .provider()
        .route_by_name(content_route)
        .ok_or_else(|| PageError::NotImplemented(format!("route {content_route}")))?;
    // The controller plugin of the route; for
    // `_entity_view` routes without a controller of their entity type, the
    // generic entity view controller (`EntityRouteEnhancer`).
    let mut controllers: Vec<String> = rupal_page::route_controller_id(&entry.route)
        .into_iter()
        .collect();
    if entry.route.default("_controller").is_none() && entry.route.default("_entity_view").is_some()
    {
        controllers.push(rupal_page::controller_id(ENTITY_VIEW_CONTROLLER));
    }
    if controllers.is_empty() {
        return Err(PageError::NotImplemented(format!(
            "controller of {content_route}"
        )));
    }
    let route_defaults: Vec<(String, String)> = entry
        .route
        .defaults()
        .iter()
        .filter_map(|(k, v)| {
            v.as_str().map(|v| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    v.to_owned(),
                )
            })
        })
        .collect();
    // TitleResolver::getTitle(): `new TranslatableMarkup($title, $args,
    // ['context' => $route->getDefault('_title_context')])`.
    let title_context = entry
        .route
        .default("_title_context")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let title = entry
        .route
        .default("_title")
        .and_then(Value::as_str)
        .map(|t| rupal_string_translation::translate(t, title_context).into_owned());
    let route_path = entry.route.path().to_owned();
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("no request context".into()))?;
    let mut theme = page_site.theme().clone();
    let mut config = load_config(site, &theme.name)
        .await
        .map_err(PageError::Setup)?;
    // AdminNegotiator: the admin theme on admin routes for users with
    // `view the administration theme`.
    let mut page_site = page_site;
    if let Some(admin) = site.admin_page.as_ref()
        && permissions.has("view the administration theme")
        && is_admin_route(site, content_route, &config)
    {
        page_site = admin;
        theme = admin.theme().clone();
        config = load_config(site, &theme.name)
            .await
            .map_err(PageError::Setup)?;
    }
    // AdminDemoNegotiator: the block region demonstration renders in the
    // theme of its `{theme}` parameter.
    // Rupal has a page site for the default and the admin theme.
    if content_route == "block.admin_demo" {
        let demo = main
            .raw_parameters
            .iter()
            .find(|(k, _)| k == "theme")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        if demo != theme.name {
            match site.admin_page.as_ref() {
                Some(admin) if admin.theme().name == demo => {
                    page_site = admin;
                    theme = admin.theme().clone();
                    config = load_config(site, &theme.name)
                        .await
                        .map_err(PageError::Setup)?;
                }
                _ => match site.page.as_ref() {
                    Some(front) if front.theme().name == demo => {
                        page_site = front;
                        theme = front.theme().clone();
                        config = load_config(site, &theme.name)
                            .await
                            .map_err(PageError::Setup)?;
                    }
                    _ => {
                        return Err(PageError::NotImplemented(format!(
                            "the block region demonstration of {demo}, a theme that is neither the default nor the admin theme"
                        )));
                    }
                },
            }
        }
    }
    // LanguageConfigFactoryOverride: the interface language's collection.
    if main.language.multilingual {
        crate::language::apply_overrides(site, &mut config.objects, &main.language.interface)
            .await
            .map_err(PageError::Setup)?;
    }
    let query_string = if main.query.is_empty() {
        String::new()
    } else {
        // `$request->query->all()` (parse_str() shape) through buildQuery().
        let q = rupal_page::context::query_array(&main.query);
        format!("?{}", rupal_component::url_helper::build_query(&q))
    };
    let destination_path = match (&main.sub_request_path, main.route) {
        (Some(p), _) => p.as_str(),
        (None, Some(_)) => main.path,
        (None, None) => "/",
    };
    // `<current>` through the outbound path processors: the alias,
    // then the language prefix of the URL language.
    let destination_path = match &main.aliases {
        Some(a) => a.alias_by_path(destination_path, &main.language.url),
        None => destination_path,
    };
    let destination_path = match main.language.path_prefix.as_str() {
        "" => destination_path.to_owned(),
        prefix => {
            let rest = destination_path.trim_start_matches('/');
            if rest.is_empty() {
                format!("/{}", prefix.trim_end_matches('/'))
            } else {
                format!("/{prefix}{rest}")
            }
        }
    };
    // RedirectDestination::get(): the request's `destination` query when
    // present (`/` for an external one), else `<current>` with the query.
    let destination = match main.query.iter().rev().find(|(k, _)| k == "destination") {
        Some((_, d))
            if rupal_component::url_helper::is_external(
                d,
                &rupal_render::default_filter_protocols(),
            ) =>
        {
            "/".to_owned()
        }
        Some((_, d)) => d.clone(),
        None => format!("{destination_path}{query_string}"),
    };
    let mut ctx = PageContext {
        request: PageRequest {
            // `path.current` of a sub-request is the sub-request's path.
            path: main
                .sub_request_path
                .clone()
                .unwrap_or_else(|| main.path.to_owned()),
            query_set: main.query_set.clone(),
            query: main.query.clone(),
            main_route: main.route.map(str::to_owned),
            main_internal_path: match main.route {
                Some(_) => main.path.trim_start_matches('/').to_owned(),
                None => String::new(),
            },
            main_is_admin: main.route.is_some_and(|r| is_admin_route(site, r, &config)),
            route: content_route.to_owned(),
            route_path,
            route_is_admin: is_admin_route(site, content_route, &config),
            destination,
            host: main.host.to_owned(),
            http_host: main.http_host.clone(),
            // PathMatcher::isFrontPage(): the internal path of the route
            // match (none on exception sub-requests).
            is_front: main.is_front
                && main.route.is_some()
                && main.sub_request_path.is_none()
                && status == StatusCode::OK,
            title: None,
            preloaded: Vec::new(),
            status: status.as_u16(),
            raw_parameters: main.raw_parameters.clone(),
            parameters: Vec::new(),
            route_defaults,
            big_pipe: rupal_render::placeholder::BigPipeRequest::default(),
            language: main.language.clone(),
            path_info: main.path_info.clone(),
            aliases: main.aliases.clone(),
        },
        account: PageAccount {
            uid: account.id(),
            roles: account.roles(false),
            permissions: permissions.names.iter().cloned().collect(),
            is_admin: permissions.is_admin,
        },
        config,
        theme: theme.name.clone(),
        theme_path: theme.path.clone(),
        regions: theme.regions.clone(),
        theme_libraries: page_site.theme_libraries().to_vec(),
        modules: site.enabled.clone(),
        installed_themes: page_site.installed_themes().to_vec(),
        drupal_version: rupal_page::DRUPAL_VERSION.into(),
        menu: menu_context(
            site,
            page_site,
            account,
            permissions,
            &main.raw,
            content_route,
            &main.language.content,
            // The path of crate::breadcrumb::build().
            if main.path_info.is_empty() || status != StatusCode::OK {
                main.sub_request_path.as_deref().unwrap_or(main.path)
            } else {
                &main.path_info
            },
            &contextual_ids(content_route, &request.post),
        )
        .await?,
        pager: Arc::new(rupal_page::pager::PagerManager::new(main.query.clone())),
        // Filled after the controller ran (its messages show on this page).
        messages: Vec::new(),
        site_root: page_site.site_root().to_path_buf(),
        render_cache: None,
        breadcrumb: None,
        tabledrag: Default::default(),
    };
    let route_no_cache = entry
        .route
        .option("no_cache")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let ctx_route_admin = ctx.request.route_is_admin;
    let page_max_age = crate::page_cache::page_max_age(&ctx.config);
    // An exception page is the response of a sub-request to system.4xx.
    let sub_request = status != StatusCode::OK;
    // The dynamic page cache request policy: CommandLineOrUnsafeMethod.
    let method_cacheable = matches!(request.method.as_str(), "GET" | "HEAD");
    // BigPipeStrategy::processPlaceholders(). A Rupal
    // theme streams its placeholders as `<template>` elements for its own
    // client.
    if site.module_enabled("big_pipe") {
        ctx.request.big_pipe = rupal_render::placeholder::BigPipeRequest {
            sub_request: sub_request || main.sub_request_path.is_some(),
            method_cacheable,
            no_big_pipe_route: entry
                .route
                .option("_no_big_pipe")
                .is_some_and(|v| !rupal_render::markup::php_empty(v)),
            has_session: main.cache.has_session,
            nojs_cookie: main.cache.big_pipe_nojs,
        };
    }
    // The cache context values of this request: the render cache and the
    // dynamic page cache vary by them.
    let layout_builder_types = if sub_request {
        Vec::new()
    } else {
        layout_builder_overridable(site, &ctx).await
    };
    let contexts = Arc::new(rupal_page_cache::contexts::manager(context_facts(
        &main,
        account,
        content_route,
        sub_request,
        &ctx,
        layout_builder_types,
    )));
    // One cache tags checksum service per request (PHP:
    // `cache_tags.invalidator.checksum`), shared by the bins of the page.
    let checksum = Arc::new(rupal_cache::DatabaseCacheTagsChecksum::new(Arc::clone(
        &site.conn,
    )));
    // The breadcrumb of the navigation top bar (`NavigationRenderer::buildTopBar()`) and of a placed
    // `system_breadcrumb_block`.
    if (ctx.module_exists("navigation") && ctx.account.has_permission("access navigation"))
        || breadcrumb_block_placed(&ctx)
    {
        ctx.breadcrumb =
            crate::breadcrumb::build(site.routes.router(), main.host, &ctx, &site.conn).await;
    }
    if crate::page_cache::render_cache_enabled() {
        ctx.render_cache = Some(crate::page_cache::render_cache(
            site,
            Arc::clone(&checksum),
            Arc::clone(&contexts),
            method_cacheable,
        ));
    }
    let dpc = if site.module_enabled("dynamic_page_cache") && method_cacheable {
        Some((
            crate::page_cache::dynamic_cache(site, checksum, contexts),
            main.cache.kill_switch.clone(),
        ))
    } else {
        None
    };
    let cached_data = match &dpc {
        Some(((cache, _), _)) => cache.get().await.ok().flatten(),
        None => None,
    };
    // A cached `CacheableResponse` that is not a page (the views feed):
    // DynamicPageCacheSubscriber::onRequest() sets it as the response.
    if let Some(root) = cached_data.as_ref().and_then(CachedRoot::from_json) {
        let mut r = root.response(&ctx);
        let status = r.status();
        let h = r.headers_mut();
        h.insert(
            rupal_page_cache::dynamic::HEADER,
            HeaderValue::from_static("HIT"),
        );
        let cacheability = finish_cacheable(
            site,
            account,
            &main,
            status,
            &root.cacheability.tags,
            page_max_age,
            h,
        );
        r.extensions_mut().insert(cacheability);
        return Ok(r);
    }
    let cached = cached_data
        .as_ref()
        .and_then(rupal_page::PreparedPage::from_json);
    let (prepared, dpc_header) = match cached {
        Some(p) => {
            ctx.messages = take_messages(&main);
            (p, Some("HIT".to_owned()))
        }
        None => {
            let manager = snapshot.plugins::<rupal_page::Controller>();
            let plugin = controllers
                .iter()
                .find_map(|id| manager.create_instance(id, ()).ok())
                .ok_or_else(|| {
                    PageError::NotImplemented(format!("controller {}", controllers.join(" or ")))
                })?;
            let content = match plugin.handle(&ctx, &request).await? {
                rupal_page::ControllerResponse::Page(content) => {
                    // MainContentViewSubscriber: the main content renderer
                    // of `_wrapper_format`.
                    let format = request
                        .query
                        .get("_wrapper_format")
                        .and_then(rupal_component::php::to_php_string)
                        .map(|b| String::from_utf8_lossy(&b).into_owned());
                    match rupal_page::ajax::AjaxWrapper::from_wrapper_format(format.as_deref())? {
                        None => *content,
                        Some(wrapper) => {
                            let response = page_site
                                .main_content_ajax(
                                    &snapshot,
                                    ctx.clone(),
                                    *content,
                                    title.as_deref().map(Value::str),
                                    content_route,
                                    Some(Arc::clone(&request)),
                                    wrapper,
                                )
                                .await?;
                            if rupal_page::htmx::is_htmx(&request.headers) {
                                return Ok(htmx_response(&response));
                            }
                            let body = page_site.ajax_body(
                                &ctx,
                                response,
                                &request.query,
                                &request.post,
                            )?;
                            let mut r = (StatusCode::OK, body).into_response();
                            for (name, value) in rupal_page::ajax::headers() {
                                if let (Ok(n), Ok(v)) = (
                                    header::HeaderName::from_bytes(name.as_bytes()),
                                    HeaderValue::from_str(value),
                                ) {
                                    r.headers_mut().insert(n, v);
                                }
                            }
                            finish_headers(r.headers_mut());
                            return Ok(r);
                        }
                    }
                }
                rupal_page::ControllerResponse::Redirect { status, location } => {
                    let mut r = crate::pipeline::redirect_response(
                        StatusCode::from_u16(status).unwrap_or(StatusCode::FOUND),
                        &location,
                    );
                    finish_headers(r.headers_mut());
                    return Ok(r);
                }
                rupal_page::ControllerResponse::Ajax(mut response) => {
                    page_site
                        .render_ajax_elements(
                            &snapshot,
                            &ctx,
                            &mut response,
                            Some(Arc::clone(&request)),
                        )
                        .await?;
                    if rupal_page::htmx::is_htmx(&request.headers) {
                        return Ok(htmx_response(&response));
                    }
                    let body =
                        page_site.ajax_body(&ctx, *response, &request.query, &request.post)?;
                    let mut r = (StatusCode::OK, body).into_response();
                    for (name, value) in rupal_page::ajax::headers() {
                        if let (Ok(n), Ok(v)) = (
                            header::HeaderName::from_bytes(name.as_bytes()),
                            HeaderValue::from_str(value),
                        ) {
                            r.headers_mut().insert(n, v);
                        }
                    }
                    finish_headers(r.headers_mut());
                    return Ok(r);
                }
                rupal_page::ControllerResponse::Response { status, body } => {
                    let mut r = (StatusCode::from_u16(status).unwrap_or(StatusCode::OK), body)
                        .into_response();
                    r.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/html; charset=utf-8"),
                    );
                    finish_headers(r.headers_mut());
                    return Ok(r);
                }
                rupal_page::ControllerResponse::Binary {
                    status,
                    headers,
                    body,
                } => {
                    let mut r = (StatusCode::from_u16(status).unwrap_or(StatusCode::OK), body)
                        .into_response();
                    let h = r.headers_mut();
                    for (name, value) in &headers {
                        if let (Ok(n), Ok(v)) = (
                            header::HeaderName::from_bytes(name.as_bytes()),
                            HeaderValue::from_str(value),
                        ) {
                            h.insert(n, v);
                        }
                    }
                    finish_binary_headers(h, &request.method);
                    return Ok(r);
                }
                rupal_page::ControllerResponse::Root {
                    status,
                    content_type,
                    element,
                } => {
                    let (body, cacheability) = page_site
                        .render_root(&snapshot, ctx.clone(), *element, Some(Arc::clone(&request)))
                        .await?;
                    let root = CachedRoot {
                        status,
                        content_type,
                        body,
                        cacheability,
                    };
                    // DynamicPageCacheSubscriber::onResponse(): a
                    // `CacheableResponse` is stored like a page.
                    let header = match &dpc {
                        Some(((cache, contexts), kill_switch)) => Some(
                            dynamic_store_root(
                                cache,
                                contexts,
                                &root,
                                rupal_page_cache::ResponseFacts {
                                    status: root.status,
                                    route_no_cache,
                                    route_admin: ctx_route_admin,
                                    kill_switch: kill_switch.is_triggered(),
                                },
                            )
                            .await,
                        ),
                        None => None,
                    };
                    let mut r = root.response(&ctx);
                    let status = r.status();
                    let h = r.headers_mut();
                    if let Some(v) = header.and_then(|v| HeaderValue::from_str(&v).ok()) {
                        h.insert(rupal_page_cache::dynamic::HEADER, v);
                    }
                    let cacheability = finish_cacheable(
                        site,
                        account,
                        &main,
                        status,
                        &root.cacheability.tags,
                        page_max_age,
                        h,
                    );
                    r.extensions_mut().insert(cacheability);
                    return Ok(r);
                }
            };
            // The page renders the messages block (a placeholder, rendered
            // last in PHP): Messenger::deleteAll() after the controller, so
            // a form's errors show on the same page; a redirect keeps them
            // for the next page.
            ctx.messages = take_messages(&main);
            let prepared = page_site
                .prepare_page(
                    &snapshot,
                    ctx.clone(),
                    content,
                    title,
                    Some(Arc::clone(&request)),
                )
                .await?;
            if let Some(r) = enforced_response(&request) {
                return Ok(r);
            }
            rupal_page::take_preload_messages(&mut ctx, &request.services.session);
            let header = match &dpc {
                Some(((cache, contexts), kill_switch)) => Some(
                    dynamic_store(
                        cache,
                        contexts,
                        &prepared,
                        rupal_page_cache::ResponseFacts {
                            status: 200,
                            route_no_cache,
                            route_admin: ctx_route_admin,
                            kill_switch: kill_switch.is_triggered(),
                        },
                    )
                    .await,
                ),
                None => None,
            };
            (prepared, header)
        }
    };
    let enforced = Arc::clone(&request);
    let page = page_site
        .finish_page(&snapshot, ctx, prepared, Some(request))
        .await?;
    if let Some(r) = enforced_response(&enforced) {
        return Ok(r);
    }
    let big_pipe = page.big_pipe.is_some();
    let mut r = match page.big_pipe {
        Some(bp) => (status, big_pipe_body(bp)).into_response(),
        None => (status, page.body).into_response(),
    };
    let h = r.headers_mut();
    if big_pipe {
        for (name, value) in rupal_page::big_pipe::BigPipeResponse::headers() {
            if let (Ok(n), Ok(v)) = (
                header::HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                h.insert(n, v);
            }
        }
    }
    for (name, value) in page.headers {
        if let (Ok(n), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(&value),
        ) {
            h.insert(n, v);
        }
    }
    if let Some(value) = dpc_header {
        let value = if sub_request {
            rupal_page_cache::dynamic::sub_request_header(status.as_u16(), Some(&value))
        } else if main.sub_request_path.is_some() && value != "HIT" {
            // The comment permalink: the dynamic page cache of the main
            // request sees the sub-request's response with the comment
            // placeholders still in it and does not store it; a HIT of the
            // sub-request keeps its header.
            "UNCACHEABLE (poor cacheability)".to_owned()
        } else {
            value
        };
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(rupal_page_cache::dynamic::HEADER, v);
        }
    }
    let cacheability = finish_cacheable(
        site,
        account,
        &main,
        status,
        &page.cache_tags,
        page_max_age,
        h,
    );
    r.extensions_mut().insert(cacheability);
    Ok(r)
}

/// The response's cacheability and the cache headers of a cacheable
/// response (an `HtmlResponse` page or a `CacheableResponse` of
/// [`rupal_page::ControllerResponse::Root`]).
fn finish_cacheable(
    site: &HttpSite,
    account: &UserSession,
    main: &MainRequest<'_>,
    status: StatusCode,
    cache_tags: &[String],
    page_max_age: i64,
    h: &mut axum::http::HeaderMap,
) -> crate::page_cache::ResponseCacheability {
    // The response's cacheability: FinishResponseSubscriber::onAllResponds()
    // (`http_response`), DefaultExceptionHtmlSubscriber (`4xx-response`),
    // AnonymousUserResponseSubscriber (`config:user.role.anonymous`).
    let mut tags = cache_tags.to_vec();
    let mut extra = vec!["http_response".to_owned()];
    if status.is_client_error() {
        extra.push("4xx-response".to_owned());
    }
    if !account.is_authenticated() && site.module_enabled("user") {
        extra.push("config:user.role.anonymous".to_owned());
    }
    // The CacheableAccessDeniedHttpException of RegisterAccessCheck: its
    // result depends on `user.settings` (`addCacheableDependency()`), so a
    // cached 403 of `user.register` goes when the setting changes.
    if status == StatusCode::FORBIDDEN
        && main.route.is_some_and(|name| {
            site.routes
                .router()
                .provider()
                .route_by_name(name)
                .is_some_and(|e| e.route.requirement("_access_user_register").is_some())
        })
    {
        extra.push("config:user.settings".to_owned());
    }
    tags = rupal_cache::merge_tags([tags.as_slice(), extra.as_slice()]);
    let main_no_cache = main.route.is_some_and(|name| {
        site.routes
            .router()
            .provider()
            .route_by_name(name)
            .and_then(|e| e.route.option("no_cache"))
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    });
    let policy =
        rupal_page_cache::policy::page_cache_response_policy(&rupal_page_cache::ResponseFacts {
            status: status.as_u16(),
            route_no_cache: main_no_cache,
            route_admin: false,
            kill_switch: main.cache.kill_switch.is_triggered(),
        });
    // FinishResponseSubscriber::onRespond().
    let cacheable = main.cache.page_cache_policy("GET") == Some(rupal_page_cache::Policy::Allow)
        && policy != Some(rupal_page_cache::Policy::Deny);
    let request_time = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.clock.now());
    finish_headers(h);
    for (name, value) in rupal_page_cache::page_cache::finish_cache_headers(
        cacheable,
        page_max_age,
        request_time,
        false,
    ) {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
    crate::page_cache::ResponseCacheability { tags, policy }
}

/// The AJAX response of an htmx request in a Rupal theme: HTML with
/// out-of-band swaps instead of Drupal's commands (`rupal_page::htmx`).
fn htmx_response(response: &rupal_render::ajax::AjaxResponse) -> Response {
    let html = rupal_page::htmx::render(response);
    let mut r = (StatusCode::OK, html.body).into_response();
    for (name, value) in rupal_page::htmx::headers()
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .chain(html.headers)
    {
        if let (Ok(n), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(&value),
        ) {
            r.headers_mut().insert(n, v);
        }
    }
    finish_headers(r.headers_mut());
    r
}

/// The streamed body of a `BigPipeResponse` (`BigPipe::sendContent()`).
/// The JS placeholders render after the handler returned: a task renders
/// them in the request's scopes (request context, database scope) and
/// sends the chunks over a channel; a closed connection ends it.
fn big_pipe_body(bp: rupal_page::big_pipe::BigPipeResponse) -> axum::body::Body {
    use futures::StreamExt;
    let has_placeholders = bp.has_placeholders();
    let signals = bp.sends_signals();
    let (tx, rx) = tokio::sync::mpsc::channel::<String>(1);
    if has_placeholders {
        let context = rupal_kernel::RequestContext::with(Clone::clone);
        let db = rupal_database::DatabaseScope::current();
        let entities = rupal_entity::memory_cache::EntityMemoryCache::current();
        let translation = rupal_string_translation::current();
        let cache_tags = rupal_cache::CacheTagsScope::current();
        let replacements = bp.stream.clone().replacements();
        let work = async move {
            let mut replacements = std::pin::pin!(replacements);
            while let Some(chunk) = replacements.next().await {
                if tx.send(chunk).await.is_err() {
                    break;
                }
            }
        };
        let work = async move {
            match cache_tags {
                Some(s) => s.enter(work).await,
                None => work.await,
            }
        };
        let work = async move {
            match entities {
                Some(e) => e.scope(work).await,
                None => work.await,
            }
        };
        let work = async move {
            match db {
                Some(db) => db.enter(work).await,
                None => work.await,
            }
        };
        let work = rupal_string_translation::scope_current(translation, Box::pin(work));
        tokio::spawn(async move {
            match context {
                Some(c) => c.scope(work).await,
                None => work.await,
            }
        });
    } else {
        drop(tx);
    }
    let replacements = futures::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|chunk| (chunk, rx))
    });
    axum::body::Body::from_stream(rupal_render::bigpipe::stream(
        bp.pre_body,
        replacements,
        signals,
        bp.post_body,
    ))
}

/// Messenger::deleteAll(): the messages of the page.
fn take_messages(main: &MainRequest<'_>) -> Vec<(String, Vec<Value>)> {
    // BatchController::batchPage() returns a `#type page` (no blocks, no
    // messages): the batch's messages stay for the page after it.
    if main.route == Some("system.batch_page.html") {
        return Vec::new();
    }
    main.session
        .as_ref()
        .map(|s| rupal_form_messages(rupal_session::messenger::Messenger::new(s).delete_all()))
        .unwrap_or_default()
}

/// `FinishResponseSubscriber` for responses that are not cacheable
/// (redirects, form responses): the fixed headers and
/// `setResponseNotCacheable()`.
pub(crate) fn finish_headers(h: &mut axum::http::HeaderMap) {
    for (name, value) in [
        ("content-language", "en"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "SAMEORIGIN"),
        ("x-generator", "Drupal 12 (https://www.drupal.org)"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    for (name, value) in rupal_page_cache::page_cache::finish_cache_headers(false, 0, 0, false) {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
}

/// `FinishResponseSubscriber::onRespond()` for a response that is not a
/// `CacheableResponseInterface`: the fixed headers,
/// `Cache-Control` of the controller or `setResponseNotCacheable()`, the
/// `Expires` date in the past; `DynamicPageCacheSubscriber` marks it
/// uncacheable.
fn finish_binary_headers(h: &mut axum::http::HeaderMap, method: &str) {
    for (name, value) in [
        ("content-language", "en"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "SAMEORIGIN"),
        ("x-generator", "Drupal 12 (https://www.drupal.org)"),
        ("expires", "Sun, 19 Nov 1978 05:00:00 GMT"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    // DynamicPageCacheSubscriber: a POST (`CommandLineOrUnsafeMethod`)
    // gets no header (a JSON response of a POST controller).
    if matches!(method, "GET" | "HEAD") {
        h.insert(
            "x-drupal-dynamic-cache",
            HeaderValue::from_static("UNCACHEABLE (no cacheability)"),
        );
    }
    if !h.contains_key(header::CACHE_CONTROL) {
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("must-revalidate, no-cache, private"),
        );
    }
}

/// `LayoutBuilderIsActiveCacheContext::getContext('node')`: the routed
/// node's `full` render display (else `default`) is Layout Builder
/// overridable. Only nodes are routed entities with
/// Layout Builder in Rupal.
async fn layout_builder_overridable(site: &HttpSite, ctx: &PageContext) -> Vec<String> {
    if !ctx.module_exists("layout_builder") {
        return Vec::new();
    }
    let Some(nid) = ctx
        .request
        .raw_parameters
        .iter()
        .find(|(k, _)| k == "node")
        .and_then(|(_, v)| v.parse::<i64>().ok())
    else {
        return Vec::new();
    };
    let bundle = match rupal_entity::memory_cache::field_value("node", nid, "type", "target_id") {
        Some(v) => Some(v),
        None => site
            .conn
            .fetch_field(
                "SELECT [type] FROM {node} WHERE [nid] = :nid",
                &rupal_database::args![":nid" => nid],
            )
            .await
            .ok()
            .flatten(),
    };
    let Some(bundle) = bundle.and_then(|v| v.to_php_string()) else {
        return Vec::new();
    };
    let display = ["full", "default"].into_iter().find_map(|mode| {
        let name = format!("core.entity_view_display.node.{bundle}.{mode}");
        let data = ctx.config.get(&name)?;
        (mode == "default" || data.get("status").is_some_and(crate::access::php_truthy))
            .then_some(name)
    });
    let flag = |name: &str, key: &str| {
        ctx.config
            .value(name, &["third_party_settings", "layout_builder", key])
            .is_some_and(crate::access::php_truthy)
    };
    match display {
        Some(name) if flag(&name, "enabled") && flag(&name, "allow_custom") => {
            vec!["node".to_owned()]
        }
        _ => Vec::new(),
    }
}

/// The cache context values of the request (sub-requests: the exception
/// route without parameters).
fn context_facts(
    main: &MainRequest<'_>,
    account: &UserSession,
    content_route: &str,
    sub_request: bool,
    ctx: &PageContext,
    layout_builder_types: Vec<String>,
) -> rupal_page_cache::contexts::RequestContextFacts {
    rupal_page_cache::contexts::RequestContextFacts {
        route_name: content_route.to_owned(),
        route_parameters: if sub_request {
            Vec::new()
        } else {
            raw_route_parameters(&ctx.request.route_defaults, &main.raw_parameters)
        },
        // NegotiationMiddleware: the query's `_format` (only a views
        // `rest_export` display reaches a page with a data format).
        format: main
            .query
            .iter()
            .find(|(k, v)| k == "_format" && !v.is_empty())
            .filter(|_| !sub_request)
            .map_or_else(|| "html".to_owned(), |(_, v)| v.clone()),
        scheme_and_http_host: format!("http://{}", main.http_host),
        host: main.host.to_owned(),
        // The `url.*` contexts read `Request::getPathInfo()`: the path
        // before the inbound processors (`/en/recipes/x`, not `/node/1`:
        // two URLs of one node are two render cache variations); a
        // sub-request reads its URL.
        path: main.sub_request_path.clone().unwrap_or_else(|| {
            if main.path_info.is_empty() {
                main.path.to_owned()
            } else {
                main.path_info.clone()
            }
        }),
        query: main.query.clone(),
        is_front: ctx.request.is_front,
        uid: account.id(),
        roles: account.roles(false),
        permissions_hash: rupal_page::permissions_hash(ctx),
        layout_builder_overridable: layout_builder_types,
        theme: ctx.theme.clone(),
        langcode: main.language.interface.clone(),
        language_types: vec![
            (
                "language_interface".to_owned(),
                main.language.interface.clone(),
            ),
            ("language_content".to_owned(), main.language.content.clone()),
            ("language_url".to_owned(), main.language.url.clone()),
        ],
        timezone: ctx
            .config
            .value("system.date", &["timezone", "default"])
            .map(crate::access::php_text)
            .unwrap_or_default(),
        session_id: main.session.as_ref().and_then(|s| s.id()),
        workspace: rupal_entity::workspaces::active_id(),
        has_session_cookie: main.cache.has_session,
        cookies: if main.cache.big_pipe_nojs {
            vec![(
                rupal_render::placeholder::NOJS_COOKIE.to_owned(),
                "1".to_owned(),
            )]
        } else {
            Vec::new()
        },
        headers: Vec::new(),
        client_ip: String::new(),
        protocol_version: "HTTP/1.1".into(),
    }
}

/// `RouteMatch::getRawParameters()`: the route defaults that do not start
/// with `_` (Views routes: `view_id`, `display_id`) are parameters too;
/// the path values replace defaults of the same name, new ones follow
/// (Symfony `UrlMatcher::mergeDefaults()` order). The `route` cache context
/// hashes this list (golden: the `[route]=system.admin_content…` cids of the
/// reference site).
fn raw_route_parameters(
    defaults: &[(String, String)],
    path: &[(String, String)],
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = defaults
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(k, v)| {
            let v = path.iter().find(|(pk, _)| pk == k).map_or(v, |(_, pv)| pv);
            (k.clone(), v.clone())
        })
        .collect();
    for (k, v) in path {
        if !out.iter().any(|(ok, _)| ok == k) {
            out.push((k.clone(), v.clone()));
        }
    }
    out
}

/// Whether an enabled block of the active theme uses the
/// `system_breadcrumb_block` plugin (its build reads `ctx.breadcrumb`).
fn breadcrumb_block_placed(ctx: &rupal_page::PageContext) -> bool {
    ctx.config
        .objects
        .range("block.block.".to_owned()..)
        .take_while(|(name, _)| name.starts_with("block.block."))
        .any(|(_, block)| {
            let text = |k: &str| block.get(k).and_then(Value::as_str).unwrap_or_default();
            text("plugin") == "system_breadcrumb_block"
                && text("theme") == ctx.theme
                && !matches!(block.get("status"), Some(Value::Bool(false)))
        })
}

/// `DynamicPageCacheSubscriber::onResponse()` for a response that was not
/// a hit: stores the prepared page when it may be cached; returns the
/// header value.
async fn dynamic_store(
    cache: &rupal_page_cache::DynamicPageCache,
    contexts: &rupal_cache::CacheContextsManager,
    prepared: &rupal_page::PreparedPage,
    response: rupal_page_cache::ResponseFacts,
) -> String {
    // Rupal's preprocess callbacks do not bubble every context that PHP's
    // do: the HTML of a page depends on the path (body class `path-*`,
    // `page--node` suggestions of 404 pages), so `url.path` is added
    // (a no-op for routes whose path follows from the route parameters).
    let mut page_contexts = prepared.contexts.clone();
    if !page_contexts.iter().any(|c| c == "url.path" || c == "url") {
        page_contexts.push("url.path".to_owned());
    }
    let cacheability = rupal_cache::CacheableMetadata {
        tags: rupal_cache::merge_tags([prepared.tags.as_slice(), &["http_response".to_owned()]]),
        contexts: page_contexts,
        max_age: prepared.max_age,
    };
    let conditions = rupal_page_cache::dynamic::AutoPlaceholderConditions::default();
    // A context that Rupal does not know cannot be varied on: not cached.
    match rupal_page_cache::dynamic::should_cache_response(&cacheability, contexts, &conditions) {
        Ok(true) => {}
        result => {
            // Diagnostic: why a page is not stored.
            if std::env::var_os("RUPAL_DYNAMIC_CACHE_LOG").is_some() {
                eprintln!(
                    "rupal: dynamic page cache: poor cacheability ({result:?}): max-age {:?}, contexts {:?}",
                    cacheability.max_age, cacheability.contexts
                );
            }
            return "UNCACHEABLE (poor cacheability)".into();
        }
    }
    if rupal_page_cache::policy::dynamic_page_cache_response_policy(&response)
        == Some(rupal_page_cache::Policy::Deny)
    {
        return "UNCACHEABLE (response policy)".into();
    }
    if let Some(reason) = rupal_only_uncacheable(prepared) {
        return reason.into();
    }
    let Some(data) = prepared.to_json() else {
        return "UNCACHEABLE (poor cacheability)".into();
    };
    // A storage error leaves the page uncached; the response is the same.
    let _ = cache.set(data, &cacheability).await;
    "MISS".into()
}

/// A `CacheableResponse` that is not a page
/// ([`rupal_page::ControllerResponse::Root`]: the views feed, the oEmbed
/// iframe) as the dynamic page cache stores it: the body before the
/// response subscribers that run after `DynamicPageCacheSubscriber`
/// (`RssResponseRelativeUrlFilter` runs again on a hit, like PHP's).
struct CachedRoot {
    status: u16,
    content_type: String,
    body: String,
    cacheability: rupal_cache::CacheableMetadata,
}

impl CachedRoot {
    const KEY: &str = "rupal_root_response";

    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            Self::KEY: {
                "status": self.status,
                "content_type": self.content_type,
                "body": self.body,
                "tags": self.cacheability.tags,
                "contexts": self.cacheability.contexts,
                "max_age": self.cacheability.max_age.to_php(),
            }
        })
    }

    fn from_json(v: &serde_json::Value) -> Option<Self> {
        let v = v.get(Self::KEY)?;
        let strings = |k: &str| -> Option<Vec<String>> {
            v.get(k)?
                .as_array()?
                .iter()
                .map(|x| x.as_str().map(str::to_owned))
                .collect()
        };
        Some(Self {
            status: u16::try_from(v.get("status")?.as_u64()?).ok()?,
            content_type: v.get("content_type")?.as_str()?.to_owned(),
            body: v.get("body")?.as_str()?.to_owned(),
            cacheability: rupal_cache::CacheableMetadata {
                tags: strings("tags")?,
                contexts: strings("contexts")?,
                max_age: rupal_cache::MaxAge::from_php(v.get("max_age")?.as_i64()?)?,
            },
        })
    }

    /// The response after the subscribers that run after the dynamic page
    /// cache: `RssResponseRelativeUrlFilter` and the content type.
    fn response(&self, ctx: &rupal_page::PageContext) -> Response {
        let mut body = self.body.clone();
        if self
            .content_type
            .to_ascii_lowercase()
            .contains("application/rss+xml")
        {
            let scheme_and_host = format!(
                "http://{}",
                if ctx.request.http_host.is_empty() {
                    &ctx.request.host
                } else {
                    &ctx.request.http_host
                }
            );
            body = rupal_page::rss::relative_url_filter(&body, &scheme_and_host);
        }
        let mut r = (
            StatusCode::from_u16(self.status).unwrap_or(StatusCode::OK),
            body,
        )
            .into_response();
        if let Ok(v) = HeaderValue::from_str(&self.content_type) {
            r.headers_mut().insert(header::CONTENT_TYPE, v);
        }
        r
    }
}

/// `DynamicPageCacheSubscriber::onResponse()` for a [`CachedRoot`]
/// response: the same checks as [`dynamic_store`]. Only a 200 response is
/// stored: the 400 of the oEmbed iframe is an exception response in PHP
/// (not proven).
async fn dynamic_store_root(
    cache: &rupal_page_cache::DynamicPageCache,
    contexts: &rupal_cache::CacheContextsManager,
    root: &CachedRoot,
    response: rupal_page_cache::ResponseFacts,
) -> String {
    if root.status != 200 {
        return "MISS".into();
    }
    let mut cacheability = root.cacheability.clone();
    cacheability.tags =
        rupal_cache::merge_tags([cacheability.tags.as_slice(), &["http_response".to_owned()]]);
    let conditions = rupal_page_cache::dynamic::AutoPlaceholderConditions::default();
    if !matches!(
        rupal_page_cache::dynamic::should_cache_response(&cacheability, contexts, &conditions),
        Ok(true)
    ) {
        return "UNCACHEABLE (poor cacheability)".into();
    }
    if rupal_page_cache::policy::dynamic_page_cache_response_policy(&response)
        == Some(rupal_page_cache::Policy::Deny)
    {
        return "UNCACHEABLE (response policy)".into();
    }
    // A storage error leaves the response uncached; the response is the same.
    let _ = cache.set(root.to_json(), &cacheability).await;
    "MISS".into()
}

/// Rupal's own rule on top of PHP's policies: a prepared page with a failed lazy build is not stored.
fn rupal_only_uncacheable(prepared: &rupal_page::PreparedPage) -> Option<&'static str> {
    if !prepared.has_failed_builds() {
        return None;
    }
    for (key, build) in &prepared.lazy {
        if let Err(error) = build {
            eprintln!("rupal: dynamic page cache skipped: lazy build {key} failed: {error}");
        }
    }
    Some("UNCACHEABLE (rupal: failed block)")
}

/// `EnforcedFormResponseSubscriber`: the response a form outside the main
/// content enforced while the page rendered (a redirect), sent in place of
/// the page.
fn enforced_response(request: &rupal_page::ControllerRequest) -> Option<Response> {
    match request.take_enforced_response()? {
        rupal_page::ControllerResponse::Redirect { status, location } => {
            let mut r = crate::pipeline::redirect_response(
                StatusCode::from_u16(status).unwrap_or(StatusCode::FOUND),
                &location,
            );
            finish_headers(r.headers_mut());
            Some(r)
        }
        rupal_page::ControllerResponse::Response { status, body } => {
            let mut r =
                (StatusCode::from_u16(status).unwrap_or(StatusCode::OK), body).into_response();
            r.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            finish_headers(r.headers_mut());
            Some(r)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::raw_route_parameters;

    /// A prepared page whose markup uses the placeholders of `used` keys.
    fn prepared_using(
        lazy: Vec<(String, Result<rupal_render::Element, String>)>,
        used: &[&str],
    ) -> rupal_page::PreparedPage {
        use rupal_php_compat::{PhpArray, Value};
        let mut placeholders = PhpArray::new();
        for key in used {
            let mut args = PhpArray::new();
            args.push(Value::str(key));
            args.push(Value::str("full"));
            args.push(Value::Null);
            let mut lb = PhpArray::new();
            lb.push(Value::str(rupal_page::variant::LAZY_CONTENT_BUILDER));
            lb.push(Value::Array(args));
            let mut el = PhpArray::new();
            el.insert("#lazy_builder", Value::Array(lb));
            placeholders.insert(
                format!("<drupal-render-placeholder {key}>").as_str(),
                Value::Array(el),
            );
        }
        let mut attached = PhpArray::new();
        attached.insert("placeholders", Value::Array(placeholders));
        rupal_page::PreparedPage {
            attached,
            ..prepared(lazy)
        }
    }

    fn prepared(
        lazy: Vec<(String, Result<rupal_render::Element, String>)>,
    ) -> rupal_page::PreparedPage {
        rupal_page::PreparedPage {
            markup: String::new(),
            attached: rupal_php_compat::PhpArray::new(),
            contexts: Vec::new(),
            tags: Vec::new(),
            max_age: rupal_cache::MaxAge::default(),
            parameters: Vec::new(),
            lazy,
            title: rupal_php_compat::Value::Null,
        }
    }

    /// the local task blocks of /user/2 failed with "access of route
    /// entity.user.canonical: _entity_access"; the stored row replayed the
    /// failure after the fix.
    #[test]
    fn a_page_with_a_failed_block_is_not_stored() {
        let ok = prepared(vec![(
            "block-1".into(),
            Ok(rupal_render::Element::default()),
        )]);
        assert_eq!(super::rupal_only_uncacheable(&ok), None);
        let builds = || {
            vec![
                ("block-1".into(), Ok(rupal_render::Element::default())),
                (
                    "block-2".into(),
                    Err("access of route entity.user.canonical: _entity_access".into()),
                ),
            ]
        };
        // A region the template does not print (default_admin's
        // `page.breadcrumb` under the navigation top bar): never rendered.
        let unused = prepared_using(builds(), &["block-1"]);
        assert!(!unused.has_failed_builds());
        let failed = prepared_using(builds(), &["block-1", "block-2"]);
        assert!(failed.has_failed_builds());
        assert_eq!(
            super::rupal_only_uncacheable(&failed),
            Some("UNCACHEABLE (rupal: failed block)")
        );
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// The `[route]` cid of `/admin/content` on the reference site hashes
    /// `a:2:{s:7:"view_id";s:7:"content";s:10:"display_id";s:6:"page_1";}`.
    #[test]
    fn raw_parameters_include_defaults_without_underscore() {
        let defaults = pairs(&[
            ("_controller", "x"),
            ("view_id", "content"),
            ("display_id", "page_1"),
        ]);
        assert_eq!(
            raw_route_parameters(&defaults, &[]),
            pairs(&[("view_id", "content"), ("display_id", "page_1")])
        );
        assert_eq!(
            raw_route_parameters(&pairs(&[("_title", "t")]), &pairs(&[("node", "1")])),
            pairs(&[("node", "1")])
        );
    }
}
