//! The top bar: the `top_bar` element (`TopBar::preRenderTopBar()`, the
//! `page_context` and `page_actions` top bar items) in default_admin's
//! `navigation/top-bar.html.twig`, with the variables of default_admin's
//! `preprocessTopBar()` (breadcrumb, local actions, form actions) and
//! `preprocessBreadcrumb()`.

use rupal_component::html::escape;
use rupal_page::entity_route::{PageAction, content_entity_route, page_actions};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;
use rupal_render::markup::markup_value;
use rupal_routing::Url;
use rupal_theme::values::url_value;

use crate::sidebar::Urls;

/// The content entity of the route as the top bar shows it.
#[derive(Debug, Clone, Default)]
pub struct RouteEntity {
    /// The entity type ID.
    pub entity_type: String,
    /// The entity ID.
    pub id: String,
    /// `label()`.
    pub label: String,
    /// The bundle (nodes).
    pub bundle: String,
    /// `isPublished()` (`None`: not `EntityPublishedInterface`).
    pub published: Option<bool>,
    /// The badge label of a moderated entity (`PageContext::getBadgeLabel()`:
    /// the moderation state, "@state (@active available)" with a pending
    /// revision).
    pub moderation_label: Option<String>,
    /// The entity language (`toUrl()` sets it as the `language` option).
    pub langcode: String,
    /// Found by `EntityRouteHelper` (a link template path): the top bar
    /// shows its title. `false`: only the route's `entity:` parameter
    /// (default_admin's breadcrumb).
    pub route_helper: bool,
}

/// Loads the content entity of a content entity route (`node`, `user`).
///
/// # Errors
///
/// Database errors.
pub async fn load_route_entity(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
) -> Result<Option<RouteEntity>, PageError> {
    // A workspace route: the link templates of
    // workspaces_ui are content entity paths; the other routes with an
    // `entity:workspace` parameter (the publish form) give the breadcrumb's
    // entity only.
    // The same for the routes with an `entity:node` parameter that are no
    // link template (`/node/{node}/layout/discard-changes`).
    let param_type = ctx
        .menu
        .as_ref()
        .and_then(|m| m.routes.route_by_name(&ctx.request.route))
        .and_then(|r| {
            r.route
                .parameters()
                .into_iter()
                .find(|p| p.kind.is_some_and(|k| k.starts_with("entity:")))
                .and_then(|p| p.kind.map(str::to_owned))
        });
    let entity_type = match (content_entity_route(ctx), param_type.as_deref()) {
        (Some(t), _) => t,
        (None, Some("entity:workspace")) => "workspace",
        (None, Some("entity:node")) => "node",
        (None, _) => return Ok(None),
    };
    let Some(id) = ctx.request.raw_parameter(entity_type) else {
        return Ok(None);
    };
    if entity_type == "workspace" {
        let label = conn
            .fetch_field(
                "SELECT [label] FROM {workspace} WHERE [id] = :id",
                &rupal_database::args![":id" => id.to_owned()],
            )
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?
            .and_then(|v| v.to_php_string());
        return Ok(label.map(|label| RouteEntity {
            entity_type: "workspace".into(),
            id: id.to_owned(),
            label,
            bundle: "workspace".into(),
            published: None,
            moderation_label: None,
            // Workspace::language(): not specified.
            langcode: "und".into(),
            route_helper: content_entity_route(ctx).is_some(),
        }));
    }
    let Ok(nid) = id.parse::<i64>() else {
        return Ok(None);
    };
    // ParamConverter + `getTranslationFromContext()`: the translation of
    // the content language, else the default translation.
    let lc = ctx.request.language.content.clone();
    let db = |e: rupal_database::Error| PageError::Setup(e.to_string());
    let text = |row: &rupal_database::Row, c: &str| {
        row.get(c)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    match entity_type {
        "node" => {
            let rows = conn
                .fetch_all(
                    "SELECT [title], [type], [status], [langcode] FROM {node_field_data} WHERE [nid] = :id AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END",
                    &rupal_database::args![":id" => nid, ":lc" => lc.clone()],
                )
                .await
                .map_err(db)?;
            let Some(mut e) = rows.first().map(|r| RouteEntity {
                entity_type: "node".into(),
                id: id.to_owned(),
                label: text(r, "title"),
                bundle: text(r, "type"),
                published: Some(text(r, "status") == "1"),
                moderation_label: None,
                langcode: text(r, "langcode"),
                route_helper: content_entity_route(ctx).is_some(),
            }) else {
                return Ok(None);
            };
            moderation_badge(ctx, conn, &mut e, nid).await?;
            Ok(Some(e))
        }
        // modules/taxonomy: the term pages.
        "taxonomy_term" => {
            let rows = conn
                .fetch_all(
                    "SELECT [name], [vid], [status], [langcode] FROM {taxonomy_term_field_data} WHERE [tid] = :id AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END",
                    &rupal_database::args![":id" => nid, ":lc" => lc.clone()],
                )
                .await
                .map_err(db)?;
            Ok(rows.first().map(|r| RouteEntity {
                entity_type: "taxonomy_term".into(),
                id: id.to_owned(),
                label: text(r, "name"),
                bundle: text(r, "vid"),
                published: Some(text(r, "status") == "1"),
                moderation_label: None,
                langcode: text(r, "langcode"),
                route_helper: true,
            }))
        }
        // modules/media.
        "media" => {
            let rows = conn
                .fetch_all(
                    "SELECT [name], [bundle], [status], [langcode] FROM {media_field_data} WHERE [mid] = :id AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END",
                    &rupal_database::args![":id" => nid, ":lc" => lc.clone()],
                )
                .await
                .map_err(db)?;
            Ok(rows.first().map(|r| RouteEntity {
                entity_type: "media".into(),
                id: id.to_owned(),
                label: text(r, "name"),
                bundle: text(r, "bundle"),
                published: Some(text(r, "status") == "1"),
                moderation_label: None,
                langcode: text(r, "langcode"),
                route_helper: true,
            }))
        }
        "user" => {
            let langcode = conn
                .fetch_field(
                    "SELECT [langcode] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
                    &rupal_database::args![":uid" => nid],
                )
                .await
                .map_err(db)?
                .and_then(|v| v.to_php_string())
                .unwrap_or_default();
            Ok(display_name(conn, nid).await?.map(|name| RouteEntity {
                entity_type: "user".into(),
                id: id.to_owned(),
                label: name,
                bundle: "user".into(),
                published: None,
                moderation_label: None,
                langcode,
                route_helper: true,
            }))
        }
        _ => Ok(None),
    }
}

/// `AccountInterface::getDisplayName()` of a user (the account name).
///
/// # Errors
///
/// Database errors.
pub async fn display_name(
    conn: &rupal_database::Connection,
    uid: i64,
) -> Result<Option<String>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    Ok(rows.first().map(|r| {
        r.get("name")
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    }))
}

/// One breadcrumb item of default_admin's template.
#[derive(Debug, Clone)]
struct Crumb {
    /// The text as HTML (plain titles escaped, markup titles as they are).
    text: String,
    url: String,
    title: Option<String>,
    data: Option<String>,
}

/// `system_breadcrumb_block` and default_admin's `preprocessBreadcrumb()`.
fn breadcrumb(
    ctx: &PageContext,
    entity: Option<&RouteEntity>,
    urls: &Urls<'_>,
) -> Option<PhpArray> {
    let crumbs = ctx
        .breadcrumb
        .as_ref()
        .map(|b| &b.links)
        .filter(|c| !c.is_empty())?;
    let mut items: Vec<Crumb> = crumbs
        .iter()
        .map(|c| Crumb {
            text: if c.markup {
                c.text.clone()
            } else {
                escape(&c.text)
            },
            url: c.url.clone(),
            title: None,
            data: None,
        })
        .collect();
    // The entity of the route's first `entity:` parameter. A static route
    // with `_entity_form` and no `parameters` option gets its type from
    // EntityResolverManager::setParametersFromEntityInformation() (the
    // workspace activate form).
    let route_entity = entity.filter(|e| {
        let Some(r) = ctx
            .menu
            .as_ref()
            .and_then(|m| m.routes.route_by_name(&ctx.request.route))
        else {
            return false;
        };
        r.route
            .parameters()
            .into_iter()
            .find(|p| p.kind.is_some_and(|k| k.starts_with("entity:")))
            .and_then(|p| p.kind.map(|k| k == format!("entity:{}", e.entity_type)))
            .unwrap_or_else(|| {
                ctx.request
                    .route_default("_entity_form")
                    .and_then(|f| f.split_once('.'))
                    .is_some_and(|(t, _)| {
                        t == e.entity_type && r.route.path().contains(&format!("{{{t}}}"))
                    })
            })
    });
    let mut operation: Option<String> = None;
    let mut entity_url: Option<(String, bool)> = None;
    if let Some(e) = route_entity {
        let type_label = match e.entity_type.as_str() {
            "user" => "account".to_owned(),
            "node" => ctx
                .config
                .string(&format!("node.type.{}", e.bundle), &["name"])
                .unwrap_or_else(|| e.bundle.clone()),
            // The bundle label (`EntityTypeBundleInfo`: the vocabulary name).
            "taxonomy_term" => ctx
                .config
                .string(&format!("taxonomy.vocabulary.{}", e.bundle), &["name"])
                .unwrap_or_else(|| e.bundle.clone()),
            "media" => ctx
                .config
                .string(&format!("media.type.{}", e.bundle), &["label"])
                .unwrap_or_else(|| e.bundle.clone()),
            other => other.to_owned(),
        };
        let route = &ctx.request.route;
        for (suffix, verb) in [
            (".canonical", "View"),
            (".delete_form", "Delete"),
            (".delete_multiple_form", "Delete"),
            (".edit_form", "Edit"),
            (".add_form", "Add"),
            (".add_page", "Add"),
            (".reset_form", "Reset"),
            (".cancel_form", "Cancel"),
            (".clone_form", "Clone"),
        ] {
            if route.starts_with("entity.") && route.contains(suffix) {
                operation = Some(format!("{verb} {type_label}"));
                break;
            }
        }
        let mut params = rupal_php_compat::PhpArray::new();
        params.insert(e.entity_type.as_str(), Value::str(&e.id));
        let canonical = format!("entity.{}.canonical", e.entity_type);
        let mut options = rupal_php_compat::PhpArray::new();
        if !e.langcode.is_empty() {
            options.insert("language", Value::str(&e.langcode));
        }
        let url = urls.string(&Url::from_route(&canonical, params.clone(), options));
        let access = ctx.menu.as_ref().is_some_and(|m| {
            m.access
                .check_named_route(&canonical, &params)
                .unwrap_or(false)
        });
        // Media without standalone URLs: the canonical route is the
        // edit form, an admin route; PHP keeps the front page link.
        entity_url = if e.entity_type == "media" {
            Some((
                urls.string(&Url::from_route(
                    "<front>",
                    rupal_php_compat::PhpArray::new(),
                    rupal_php_compat::PhpArray::new(),
                )),
                true,
            ))
        } else {
            Some((url, access))
        };
    }
    let mut out_items = Vec::new();
    for (i, mut item) in items.drain(..).enumerate() {
        if i == 0 {
            item.text = escape("Back to site");
            item.title = Some("Return to site content".into());
            match &entity_url {
                Some((url, true)) => item.url.clone_from(url),
                _ => item.data = Some("data-toolbar-escape-admin".into()),
            }
        } else if entity_url.as_ref().is_some_and(|(u, _)| *u == item.url) {
            continue;
        }
        out_items.push(item);
    }
    if route_entity.is_some_and(|e| e.entity_type == "node") {
        out_items.truncate(1);
    }
    if let Some(op) = operation {
        out_items.push(Crumb {
            text: escape(&op),
            url: String::new(),
            title: None,
            data: None,
        });
    }
    // default_admin's navigation/breadcrumb.html.twig with the items of
    // preprocessBreadcrumb().
    let mut list = PhpArray::new();
    for item in out_items {
        let mut i = PhpArray::new();
        i.insert("text", markup_value(&item.text));
        i.insert("url", Value::str(&item.url));
        let mut attributes = PhpArray::new();
        if let Some(t) = &item.title {
            attributes.insert("title", Value::str(t));
        }
        if let Some(d) = &item.data {
            attributes.insert("data", Value::str(d));
        }
        i.insert("attributes", Value::Array(attributes));
        list.push(Value::Array(i));
    }
    let mut context = PhpArray::new();
    context.insert("breadcrumb", Value::Array(list));
    // A Rupal theme renders its own top bar (the page top of a Drupal theme
    // only).
    #[cfg(feature = "drupal-themes")]
    {
        let mut el = PhpArray::new();
        el.insert("#type", Value::str("inline_template"));
        el.insert(
            "#template",
            Value::str("{% include '@default_admin/navigation/breadcrumb.html.twig' %}"),
        );
        el.insert("#context", Value::Array(context));
        Some(el)
    }
    #[cfg(not(feature = "drupal-themes"))]
    {
        let _ = context;
        None
    }
}

fn route_cache() -> Value {
    let mut contexts = PhpArray::new();
    contexts.push(Value::str("route"));
    let mut cache = PhpArray::new();
    cache.insert("contexts", Value::Array(contexts));
    Value::Array(cache)
}

fn strings(list: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for s in list {
        a.push(Value::str(s));
    }
    Value::Array(a)
}

/// A `#type component` element.
fn component(id: &str, props: PhpArray, slots: PhpArray) -> Value {
    let mut c = PhpArray::new();
    c.insert("#type", Value::str("component"));
    c.insert("#component", Value::str(id));
    c.insert("#props", Value::Array(props));
    c.insert("#slots", Value::Array(slots));
    Value::Array(c)
}

/// content_moderation in `PageContext`: on
/// the routes that load the latest revision (`load_latest_revision`: the
/// entity form routes and the latest version page) the label and status of
/// the active revision; the badge label of a moderated node.
async fn moderation_badge(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    e: &mut RouteEntity,
    nid: i64,
) -> Result<(), PageError> {
    let setup = |err: String| PageError::Setup(err);
    let Some(workflow) = rupal_entity::access::moderation_workflow(conn, "node", &e.bundle)
        .await
        .map_err(|x| setup(x.to_string()))?
    else {
        return Ok(());
    };
    let Some(t) = rupal_entity::entity_type::entity_type("node") else {
        return Ok(());
    };
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|x| setup(x.to_string()))?;
    let Some(default) = storage
        .load_entity(nid)
        .await
        .map_err(|x| setup(x.to_string()))?
    else {
        return Ok(());
    };
    let latest_route = matches!(
        ctx.request.route.as_str(),
        "entity.node.edit_form" | "entity.node.delete_form" | "entity.node.latest_version"
    );
    let active = storage
        .load_active_entity(nid, Some(&ctx.request.language.content))
        .await
        .map_err(|x| setup(x.to_string()))?;
    let entity = match (&active, latest_route) {
        (Some(a), true) => a,
        _ => &default,
    };
    if latest_route && e.langcode == entity.langcode() {
        if let Some(title) = entity
            .get_value("title", "value")
            .and_then(|v| v.to_php_string())
        {
            e.label = title;
        }
        e.published = Some(
            entity
                .get_value("status", "value")
                .and_then(|v| v.to_php_string())
                .is_some_and(|v| v == "1"),
        );
    }
    let mut label = state_label(conn, entity, &workflow).await?;
    let pending = rupal_entity::access::pending_revision(conn, &default)
        .await
        .map_err(|x| setup(x.to_string()))?;
    if pending.is_some()
        && entity.is_default_revision()
        && let Some(a) = &active
    {
        let active_label = state_label(conn, a, &workflow).await?;
        label = active_badge_label(&label, &active_label);
    }
    e.moderation_label = Some(label);
    Ok(())
}

/// The label of an entity's moderation state.
async fn state_label(
    conn: &rupal_database::Connection,
    entity: &rupal_entity::save::ContentEntity,
    workflow: &rupal_entity::access::ModerationWorkflow,
) -> Result<String, PageError> {
    let id = rupal_entity::access::moderation_state_id(conn, entity, workflow)
        .await
        .map_err(|x| PageError::Setup(x.to_string()))?;
    Ok(workflow.state(&id).map(|s| s.label).unwrap_or(id))
}

/// `t('@state_label (@active_state_label available)')`.
fn active_badge_label(state: &str, active: &str) -> String {
    let template =
        rupal_string_translation::translate("@state_label (@active_state_label available)", "");
    template
        .replace("@state_label", state)
        .replace("@active_state_label", active)
}

/// `PageContext::build()` (the `page_context` top bar item): the
/// `navigation:title` and `navigation:badge` components.
fn page_context(entity: Option<&RouteEntity>) -> PhpArray {
    let mut build = PhpArray::new();
    build.insert("#cache", route_cache());
    let Some(e) = entity.filter(|e| e.route_helper && !e.label.is_empty()) else {
        return build;
    };
    let mut props = PhpArray::new();
    props.insert("icon", Value::str("database"));
    props.insert("html_tag", Value::str("span"));
    props.insert("modifiers", strings(&["ellipsis", "xs"]));
    props.insert("extra_classes", strings(&["top-bar__title"]));
    let mut slots = PhpArray::new();
    slots.insert("content", Value::str(&e.label));
    build.push(component("navigation:title", props, slots));
    if let Some(published) = e.published {
        let (status, label) = if published {
            ("success", "Published")
        } else {
            ("info", "Unpublished")
        };
        let label = e.moderation_label.as_deref().unwrap_or(label);
        let mut props = PhpArray::new();
        props.insert("status", Value::str(status));
        let mut slots = PhpArray::new();
        slots.insert("label", Value::str(label));
        build.push(component("navigation:badge", props, slots));
    }
    build
}

/// The `top_bar_page_action` element of a local task
/// (`NavigationRenderer::getLocalTasks()`).
fn page_action(a: &PageAction, urls: &Urls<'_>) -> PhpArray {
    // Collects the CSRF placeholders of the URL (attached by the caller).
    let _ = urls.string(&a.url);
    let mut options = a.options.clone();
    if !options.contains_key("set_active_class") {
        options.insert("set_active_class", Value::Bool(true));
    }
    let mut url = a.url.clone();
    for (k, v) in options.iter() {
        url.options.insert(k.clone(), v.clone());
    }
    let mut link = PhpArray::new();
    link.insert("#type", Value::str("link"));
    link.insert("#title", Value::str(&a.title));
    link.insert("#url", url_value(&url));
    link.insert("#options", Value::Array(options));
    let mut build = PhpArray::new();
    build.insert("#theme", Value::str("top_bar_page_action"));
    build.insert("#link", Value::Array(link));
    build.insert("#access", Value::Bool(a.access));
    build
}

/// `PageActions::build()` (the `page_actions` top bar item):
/// `top-bar-page-actions.html.twig` with the featured edit task.
fn page_actions_build(ctx: &PageContext, actions: &[PageAction], urls: &Urls<'_>) -> PhpArray {
    let mut build = PhpArray::new();
    build.insert("#cache", route_cache());
    if actions.is_empty() {
        return build;
    }
    // getFeaturedPageActions(): the edit form task on canonical routes.
    let mut featured: Option<&PageAction> = None;
    let route = &ctx.request.route;
    if let Some(rest) = route.strip_prefix("entity.")
        && let Some((entity_type, op)) = rest.split_once('.')
        && (op == "canonical" || op == "latest_version")
    {
        let edit = format!("entity.{entity_type}.edit_form");
        featured = actions.iter().find(|a| a.id == edit && a.access);
    }
    let mut featured_list = PhpArray::new();
    if let Some(f) = featured {
        let mut icon = PhpArray::new();
        icon.insert("icon_id", Value::str("pencil"));
        let mut item = PhpArray::new();
        item.insert("page_action", Value::Array(page_action(f, urls)));
        item.insert("icon", Value::Array(icon));
        featured_list.insert(f.id.as_str(), Value::Array(item));
    }
    let mut rest = PhpArray::new();
    for a in actions
        .iter()
        .filter(|a| featured.is_none_or(|f| f.id != a.id))
    {
        rest.insert(a.id.as_str(), Value::Array(page_action(a, urls)));
    }
    build.insert("#theme", Value::str("top_bar_page_actions"));
    build.insert("#page_actions", Value::Array(rest));
    build.insert("#featured_page_actions", Value::Array(featured_list));
    build
}

/// The form actions of a content form (`Helper::formActions()`: the sticky
/// actions container with the sidebar toggle).
const FORM_ACTIONS: &str = "<div class=\"sticky-form-actions js-form-wrapper form-wrapper\" data-drupal-selector=\"edit-default-admin-sticky-actions\" id=\"edit-default-admin-sticky-actions\"><a href=\"#toggle-sidebar\" class=\"meta-sidebar__trigger trigger\" role=\"button\" title=\"Hide sidebar panel\" aria-controls=\"default_admin_sidebar\"><span class=\"visually-hidden\">Hide sidebar panel</span></a></div>";

/// Element properties that carry what default_admin's `preprocessTopBar()`
/// renders (local actions, form actions, breadcrumb) to its Rupal port,
/// [`preprocess_top_bar_default_admin`].
const LOCAL_ACTIONS_PROP: &str = "#rupal_default_admin_local_actions";
const FORM_ACTIONS_PROP: &str = "#rupal_default_admin_form_actions";
const BREADCRUMB_PROP: &str = "#rupal_default_admin_breadcrumbs";

/// `NavigationThemeHooks::preprocessTopBar()`: the regions of the element.
pub fn preprocess_top_bar(v: &mut PhpArray) {
    let element = match v.get("element") {
        Some(Value::Array(e)) => e.clone(),
        _ => PhpArray::new(),
    };
    for region in ["tools", "context", "actions"] {
        v.insert(region, element.get(region).cloned().unwrap_or(Value::Null));
    }
}

/// default_admin's `preprocessTopBar()`: the local actions, the form actions
/// of content forms and the breadcrumb (built by [`build`]; PHP renders the
/// blocks here, Rupal's template prints the render arrays).
pub fn preprocess_top_bar_default_admin(v: &mut PhpArray) {
    let element = match v.get("element") {
        Some(Value::Array(e)) => e.clone(),
        _ => PhpArray::new(),
    };
    let mut libraries = vec!["default_admin/top_bar"];
    if let Some(actions) = element.get(LOCAL_ACTIONS_PROP) {
        v.insert("default_admin_local_actions", actions.clone());
    }
    if let Some(form_actions) = element.get(FORM_ACTIONS_PROP) {
        v.insert("default_admin_form_actions", form_actions.clone());
        v.insert(
            "default_admin_form_actions_class",
            Value::str("sticky-form-actions--preprocessed"),
        );
        libraries.push("default_admin/top_bar");
    }
    if let Some(breadcrumb) = element.get(BREADCRUMB_PROP) {
        v.insert("default_admin_breadcrumbs", breadcrumb.clone());
    }
    libraries.push("default_admin/top_bar");
    let mut attached = match v.get("#attached") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut list = match attached.get("library") {
        Some(Value::Array(l)) => l.clone(),
        _ => PhpArray::new(),
    };
    for l in libraries {
        list.push(Value::str(l));
    }
    attached.insert("library", Value::Array(list));
    v.insert("#attached", Value::Array(attached));
}

/// `NavigationRenderer::doBuildTopBar()`: the `top_bar` element after
/// `TopBar::preRenderTopBar()` (the `page_context` and `page_actions` items),
/// rendered by default_admin's `navigation/top-bar.html.twig`.
///
/// # Errors
///
/// Access checks Rupal does not have.
pub fn build(ctx: &PageContext, entity: Option<&RouteEntity>) -> Result<Element, PageError> {
    let Some(menu) = ctx.menu.as_ref() else {
        return Err(PageError::NotImplemented(
            "navigation top bar: no menu context".into(),
        ));
    };
    let urls = Urls::new(menu, ctx);
    let actions = page_actions(ctx)?;
    let mut top = PhpArray::new();
    top.insert("#theme", Value::str("top_bar"));
    let mut own = PhpArray::new();
    own.insert("library", strings(&["navigation/internal.navigation"]));
    top.insert("#attached", Value::Array(own));
    top.insert("tools", Value::Array(PhpArray::new()));
    let mut context = PhpArray::new();
    context.insert("page_context", Value::Array(page_context(entity)));
    top.insert("context", Value::Array(context));
    let mut region_actions = PhpArray::new();
    region_actions.insert(
        "page_actions",
        Value::Array(page_actions_build(ctx, &actions, &urls)),
    );
    top.insert("actions", Value::Array(region_actions));
    // default_admin preprocessTopBar(): the local actions block.
    let local_actions = menu.local_actions_for(
        &ctx.request.route,
        &ctx.request.destination,
        &ctx.request.query,
    )?;
    if local_actions.iter().any(|(_, a)| {
        !matches!(
            a.as_array().and_then(|a| a.get("#access")),
            Some(Value::Bool(false))
        )
    }) {
        top.insert(LOCAL_ACTIONS_PROP, Value::Array(local_actions));
    }
    if rupal_page::themes::is_content_form(ctx) {
        top.insert(FORM_ACTIONS_PROP, markup_value(FORM_ACTIONS));
    }
    if let Some(b) = breadcrumb(ctx, entity, &urls) {
        top.insert(BREADCRUMB_PROP, Value::Array(b));
    }
    let mut el = Element::from_php(&top).map_err(|e| PageError::Setup(e.to_string()))?;
    let mut attached = el.attached.take().unwrap_or_default();
    csrf_placeholders(&urls, &mut attached);
    el.attached = Some(attached);
    // Cacheability: the local tasks (route, layout builder's access check,
    // the entity) and the breadcrumb (url.path.parent, url.path.is_front).
    let node = ctx
        .request
        .route
        .starts_with("entity.node.")
        .then(|| ctx.request.raw_parameter("node"))
        .flatten();
    let mut contexts = vec!["route".to_owned()];
    if node.is_some() && ctx.module_exists("layout_builder") {
        contexts.push("layout_builder_is_active:node".into());
    }
    contexts.push("url.path.parent".into());
    contexts.push("url.path.is_front".into());
    contexts.extend(crate::url_language_contexts(ctx));
    let mut tags = vec!["local_task".to_owned()];
    if let (Some(nid), Some(e)) = (node, entity) {
        if ctx.module_exists("layout_builder") {
            tags.push(format!(
                "config:core.entity_view_display.node.{}.default",
                e.bundle
            ));
        }
        tags.push(format!("node:{nid}"));
    }
    let c = el.cache_mut();
    c.contexts = Some(contexts);
    c.tags = Some(tags);
    Ok(el)
}

/// `#attached['placeholders']` for the CSRF tokens of generated URLs
/// (`RouteProcessorCsrf`).
pub fn csrf_placeholders(urls: &Urls<'_>, attached: &mut PhpArray) {
    let list = urls.csrf.borrow();
    if list.is_empty() {
        return;
    }
    let mut placeholders = rupal_php_compat::PhpArray::new();
    for (placeholder, path) in list.iter() {
        let mut args = rupal_php_compat::PhpArray::new();
        args.push(Value::str(path));
        let mut lb = rupal_php_compat::PhpArray::new();
        lb.push(Value::str(rupal_page::CSRF_TOKEN_PLACEHOLDER));
        lb.push(Value::Array(args));
        let mut ph = rupal_php_compat::PhpArray::new();
        ph.insert("#lazy_builder", Value::Array(lb));
        placeholders.insert(placeholder.as_str(), Value::Array(ph));
    }
    attached.insert("placeholders", Value::Array(placeholders));
}
