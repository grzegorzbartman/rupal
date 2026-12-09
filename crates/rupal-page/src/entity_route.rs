//! What the navigation top bar and the local tasks block share: `EntityRouteHelper` of the navigation module (content
//! entity routes) and `NavigationRenderer::getLocalTasks()` (the local
//! tasks of a content entity route as page actions).

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::{PageContext, PageError};

/// The link templates of the core content entity types (all but
/// `collection`), as route paths: `EntityRouteHelper::getContentEntityPaths()`.
const CONTENT_ENTITY_PATHS: &[(&str, &str)] = &[
    ("/node/{node}", "node"),
    ("/node/add", "node"),
    ("/node/add/{node_type}", "node"),
    ("/node/{node}/edit", "node"),
    ("/node/{node}/delete", "node"),
    ("/admin/content/node/delete", "node"),
    ("/node/{node}/revisions", "node"),
    ("/node/{node}/revisions/{node_revision}/view", "node"),
    ("/node", "node"),
    // `isLayoutBuilderEntityType()`: the canonical path + `/layout` (the
    // route exists only while layout_builder is enabled; its overrides
    // routes are ported for nodes).
    ("/node/{node}/layout", "node"),
    ("/user/{user}", "user"),
    ("/user/{user}/edit", "user"),
    ("/user/{user}/cancel", "user"),
    ("/taxonomy/term/{taxonomy_term}", "taxonomy_term"),
    ("/taxonomy/term/{taxonomy_term}/edit", "taxonomy_term"),
    ("/taxonomy/term/{taxonomy_term}/delete", "taxonomy_term"),
    ("/taxonomy/term/{taxonomy_term}/revisions", "taxonomy_term"),
    ("/comment/{comment}", "comment"),
    ("/comment/{comment}/edit", "comment"),
    ("/comment/{comment}/delete", "comment"),
    // Media (`standalone_url` off: the canonical path is the edit form).
    ("/media/add", "media"),
    ("/media/add/{media_type}", "media"),
    ("/media/{media}/edit", "media"),
    ("/media/{media}/delete", "media"),
    ("/media/delete", "media"),
    ("/media/{media}/revisions/{media_revision}/view", "media"),
    ("/media/{media}/revision/{media_revision}/delete", "media"),
    ("/media/{media}/revision/{media_revision}/revert", "media"),
    ("/media/{media}/revisions", "media"),
    ("/admin/content/block/{block_content}", "block_content"),
    (
        "/admin/content/block/{block_content}/delete",
        "block_content",
    ),
    (
        "/admin/structure/menu/item/{menu_link_content}/edit",
        "menu_link_content",
    ),
    (
        "/admin/structure/menu/item/{menu_link_content}/delete",
        "menu_link_content",
    ),
    // workspaces_ui's link templates (WorkspacesUiHooks::entityTypeBuild()) and the layout path of Layout Builder.
    (
        "/admin/config/workflow/workspaces/manage/{workspace}",
        "workspace",
    ),
    ("/admin/config/workflow/workspaces/add", "workspace"),
    (
        "/admin/config/workflow/workspaces/manage/{workspace}/edit",
        "workspace",
    ),
    (
        "/admin/config/workflow/workspaces/manage/{workspace}/delete",
        "workspace",
    ),
    (
        "/admin/config/workflow/workspaces/manage/{workspace}/activate",
        "workspace",
    ),
];

/// `EntityRouteHelper::isContentEntityRoute()`: the entity type ID when the
/// current route's path is a link template of a content entity type.
pub fn content_entity_route(ctx: &PageContext) -> Option<&'static str> {
    entity_type_of_path(&ctx.request.route_path)
}

/// The link templates that content_translation adds to the entity types
/// with a canonical link (`ContentTranslationHooks::entityTypeAlter()`, and the `latest-version` template of
/// content_moderation (`EntityTypeInfo::entityTypeAlter()`): suffixes of the canonical path. The routes exist only
/// while the modules are enabled.
const CONTENT_TRANSLATION_SUFFIXES: [&str; 5] = [
    "/latest",
    "/translations",
    "/translations/add/{source}/{target}",
    "/translations/edit/{language}",
    "/translations/delete/{language}",
];

fn entity_type_of_path(route_path: &str) -> Option<&'static str> {
    let find = |path: &str| {
        CONTENT_ENTITY_PATHS
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, t)| *t)
    };
    find(route_path).or_else(|| {
        CONTENT_TRANSLATION_SUFFIXES.iter().find_map(|suffix| {
            let canonical = route_path.strip_suffix(suffix)?;
            let t = find(canonical)?;
            // Only a canonical link template (`/{entity_type}` last).
            canonical.ends_with(&format!("{{{t}}}")).then_some(t)
        })
    })
}

/// `EntityRouteHelper::getContentEntityFromRoute()`: the upcast entity
/// parameter of a content entity route (an object value with recorded
/// methods), if the controller provided it.
pub fn content_entity_from_route(ctx: &PageContext) -> Option<(&'static str, &Value)> {
    let entity_type = content_entity_route(ctx)?;
    ctx.request
        .parameters
        .iter()
        .find(|(k, v)| k == entity_type && matches!(v, Value::Object(_)))
        .map(|(_, v)| (entity_type, v))
}

/// One page action: a local task of the current content entity route.
#[derive(Debug, Clone)]
pub struct PageAction {
    /// The local task plugin ID.
    pub id: String,
    /// The link title.
    pub title: String,
    /// The link URL.
    pub url: Url,
    /// The localized options of the link.
    pub options: PhpArray,
    /// `#access` of the task.
    pub access: bool,
}

/// `NavigationRenderer::getLocalTasks()['page_actions']`: the level-0 local
/// tasks of a content entity route, by weight, without the task of the
/// current route. Empty on other routes.
///
/// # Errors
///
/// Route access checks Rupal does not have.
pub fn page_actions(ctx: &PageContext) -> Result<Vec<PageAction>, PageError> {
    if content_entity_route(ctx).is_none() {
        return Ok(Vec::new());
    }
    let Some(menu) = ctx.menu.as_ref() else {
        return Ok(Vec::new());
    };
    let levels = menu.local_task_tabs(&ctx.request.route)?;
    let Some(tabs) = levels.first() else {
        return Ok(Vec::new());
    };
    let mut list: Vec<(i64, PageAction)> = Vec::new();
    for (id, tab) in tabs.iter() {
        let Value::Array(tab) = tab else { continue };
        let Some(Value::Array(link)) = tab.get("#link") else {
            continue;
        };
        let Some(url) = link
            .get("url")
            .and_then(rupal_theme::values::url_from_value)
        else {
            continue;
        };
        if let rupal_routing::UrlTarget::Route { name, .. } = &url.target
            && *name == ctx.request.route
        {
            continue;
        }
        let weight = match tab.get("#weight") {
            Some(Value::Int(w)) => *w,
            _ => 0,
        };
        let mut options = match link.get("localized_options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        if !options.contains_key("set_active_class") {
            options.insert("set_active_class", Value::Bool(true));
        }
        list.push((
            weight,
            PageAction {
                id: String::from_utf8_lossy(&id.to_php_string()).into_owned(),
                title: link
                    .get("title")
                    .map(crate::context::php_text)
                    .unwrap_or_default(),
                url,
                options,
                access: !matches!(tab.get("#access"), Some(Value::Bool(false))),
            },
        ));
    }
    list.sort_by_key(|(w, _)| *w);
    Ok(list.into_iter().map(|(_, a)| a).collect())
}

/// `NavigationHooks::blockBuildLocalTasksBlockAlter()`: the local tasks
/// block is hidden when the navigation top bar shows them as page actions.
pub fn navigation_shows_local_tasks(ctx: &PageContext) -> bool {
    // A Rupal theme prints no navigation top bar (its `html` template has
    // no `page_top`): the local tasks block keeps the tabs.
    !rupal_template::is_rupal_theme(&ctx.theme)
        && ctx.module_exists("navigation")
        && ctx.account.has_permission("access navigation")
        && page_actions(ctx).is_ok_and(|a| !a.is_empty())
}

#[cfg(test)]
mod tests {
    use super::entity_type_of_path;

    #[test]
    fn content_translation_link_templates_are_entity_routes() {
        assert_eq!(entity_type_of_path("/node/{node}"), Some("node"));
        assert_eq!(
            entity_type_of_path("/node/{node}/translations"),
            Some("node")
        );
        assert_eq!(
            entity_type_of_path("/node/{node}/translations/add/{source}/{target}"),
            Some("node")
        );
        assert_eq!(
            entity_type_of_path("/taxonomy/term/{taxonomy_term}/translations/delete/{language}"),
            Some("taxonomy_term")
        );
        // Not a canonical link template.
        assert_eq!(entity_type_of_path("/node/{node}/edit/translations"), None);
        assert_eq!(entity_type_of_path("/admin/translations"), None);
    }
}
