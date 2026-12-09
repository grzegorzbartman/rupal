//! `EntityViewController::view()` (the `_controller` that
//! `EntityRouteEnhancer` sets for `_entity_view` routes) for nodes.

use std::borrow::Cow;

use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent, MainContentFuture,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::view;

/// `\Drupal\Core\Entity\Controller\EntityViewController::view()`.
#[plugin(Controller, id = "Drupal\\Core\\Entity\\Controller\\EntityViewController.view", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\Core\\Entity\\Controller\\EntityViewController::view"),
})]
#[derive(Debug)]
pub struct EntityViewController;

impl CreatePlugin<Controller> for EntityViewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn head_link(rel: &str, href: &str) -> Value {
    let mut attrs = PhpArray::new();
    attrs.insert("rel", Value::str(rel));
    attrs.insert("href", Value::str(href));
    let mut item = PhpArray::new();
    item.push(Value::Array(attrs));
    Value::Array(item)
}

/// `NodeController::revisionShow()` (`entity.node.revision`): the
/// revision of `{node_revision}` through the entity view controller, without
/// the render cache keys of the default revision.
#[plugin(Controller, id = "Drupal\\node\\Controller\\NodeController.revisionShow", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\node\\Controller\\NodeController::revisionShow"),
})]
#[derive(Debug)]
pub struct RevisionShowController;

impl CreatePlugin<Controller> for RevisionShowController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for RevisionShowController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "NodeController::revisionShow needs the database".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a std::sync::Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            EntityViewController
                .build(ctx, &request.services.conn, Some(request))
                .await
        })
    }
}

/// `EntityOperations::entityView()` of content_moderation: the conditions
/// of the `content_moderation_control` form (a moderated entity, the
/// component in the display, not a published (formerly) default revision,
/// the latest (translation-affecting) revision).
async fn moderation_control_applies(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    page: &view::NodePage,
    view_mode: &str,
) -> Result<bool, PageError> {
    let node = &page.node;
    if !view::moderated_bundle(ctx, "node", &node.bundle()) {
        return Ok(false);
    }
    if view::render_display(ctx, page, view_mode)
        .component("content_moderation_control")
        .is_none()
    {
        return Ok(false);
    }
    let int = |v: Option<&rupal_database::Value>| {
        v.and_then(rupal_database::Value::to_php_string)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let published = int(node.get_value("status", "value")) == 1;
    let was_default = int(node.get_value("revision_default", "value")) == 1;
    if (node.is_default_revision() || was_default) && published {
        return Ok(false);
    }
    let nid = node.id().unwrap_or(0);
    let vid = node.revision_id().unwrap_or(0);
    let max = |sql: &'static str, langcode: Option<String>| async move {
        let args = match langcode {
            Some(l) => rupal_database::args![":nid" => nid, ":langcode" => l],
            None => rupal_database::args![":nid" => nid],
        };
        conn.fetch_field(sql, &args)
            .await
            .map(|v| int(v.as_ref()))
            .map_err(|e| PageError::Setup(e.to_string()))
    };
    // isLatestRevision() || isLatestTranslationAffectedRevision().
    let latest = max(
        "SELECT MAX([vid]) FROM {node_revision} WHERE [nid] = :nid",
        None,
    )
    .await?;
    if latest == vid {
        return Ok(true);
    }
    let affected = max(
        "SELECT MAX([vid]) FROM {node_field_revision} WHERE [nid] = :nid AND [langcode] = :langcode AND [revision_translation_affected] = 1",
        Some(node.langcode()),
    )
    .await?;
    Ok(affected == vid)
}

impl EntityViewController {
    /// `EntityViewController::view()`; with the request, the forms of the
    /// build (content_moderation's control).
    async fn build(
        &self,
        ctx: &PageContext,
        conn: &rupal_database::Connection,
        request: Option<&std::sync::Arc<ControllerRequest>>,
    ) -> Result<ControllerResponse, PageError> {
        {
            // NodeController::revisionShow() views the revision in `full`.
            let revision = (ctx.request.route == "entity.node.revision")
                .then(|| ctx.request.raw_parameter("node_revision"))
                .flatten()
                .and_then(|v| v.parse::<i64>().ok());
            let spec = match revision {
                Some(_) => "node.full",
                None => ctx.request.route_default("_entity_view").unwrap_or(""),
            };
            let (entity_type, view_mode) = spec.split_once('.').unwrap_or((spec, "full"));
            if entity_type != "node" {
                return Err(PageError::NotImplemented(format!(
                    "entity view of {entity_type}"
                )));
            }
            let nid = ctx
                .request
                .raw_parameter("node")
                .and_then(|n| n.parse::<i64>().ok())
                .ok_or_else(|| PageError::Setup("no node parameter".into()))?;
            // ParamConverter: the translation of the content language; the
            // latest version page (`load_latest_revision`) loads the latest
            // translation-affecting revision.
            let langcode = &ctx.request.language.content;
            let page = if let Some(vid) = revision {
                view::load_revision(conn, &ctx.config, "node", vid, langcode).await?
            } else if ctx.request.route == "entity.node.latest_version" {
                view::load_latest_in(conn, &ctx.config, nid, langcode).await?
            } else {
                view::load_in(conn, &ctx.config, nid, langcode).await?
            }
            .ok_or_else(|| PageError::Setup(format!("node {nid} vanished")))?;
            let mut build = view::view(ctx, &page, view_mode)?;
            // content_moderation's hook_entity_view(): the moderation
            // control, weighted by the display.
            if moderation_control_applies(ctx, conn, &page, view_mode).await? {
                let Some(req) = request else {
                    return Err(PageError::NotImplemented(
                        "content_moderation control without the request".into(),
                    ));
                };
                let workflow =
                    rupal_entity::access::moderation_workflow(conn, "node", &page.node.bundle())
                        .await
                        .map_err(|e| PageError::Setup(e.to_string()))?
                        .ok_or_else(|| PageError::Setup("no workflow".into()))?;
                let default_langcode = ctx
                    .config
                    .value("system.site", &["default_langcode"])
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_else(|| "en".into());
                let form = rupal_entity_form::moderation::EntityModerationForm::new(
                    &ctx.account,
                    page.node.clone(),
                    workflow,
                    req.services.clone(),
                    default_langcode,
                )
                .await?;
                match rupal_page::form::get_form(&form, ctx, req).await? {
                    Ok(mut element) => {
                        if let Some(c) = view::render_display(ctx, &page, view_mode)
                            .component("content_moderation_control")
                        {
                            element.insert("#weight", c.weight.clone());
                        }
                        build.insert("content_moderation_control", Value::Array(element));
                    }
                    Err(response) => return Ok(response),
                }
            }

            // EntityViewController::view().
            build.insert("#entity_type", Value::str("node"));
            let host = if ctx.request.http_host.is_empty() {
                &ctx.request.host
            } else {
                &ctx.request.http_host
            };
            // `toUrl('canonical')`: the URL in the node's language.
            let langcode = page
                .node
                .get_value("langcode", "value")
                .and_then(rupal_database::Value::to_php_string)
                .unwrap_or_else(|| "en".into());
            // UrlGenerator: `rawurlencode()` of the path, slashes kept.
            let encode =
                |p: String| rupal_component::php::rawurlencode(p.as_bytes()).replace("%2F", "/");
            let url = format!(
                "http://{host}{}",
                encode(
                    ctx.request
                        .language
                        .path_in_language(&view::node_url(nid), &langcode)
                )
            );
            // The shortlink has the `alias` option: no path alias.
            let shortlink = format!(
                "http://{host}{}",
                encode(ctx.request.language.path_in_language_with(
                    &view::node_url(nid),
                    &langcode,
                    true
                ))
            );
            let mut attached = PhpArray::new();
            let mut links = PhpArray::new();
            links.push(head_link("canonical", &url));
            links.push(head_link("shortlink", &shortlink));
            attached.insert("html_head_link", Value::Array(links));
            build.insert("#attached", Value::Array(attached));
            if let Some(Value::Array(cache)) = build.get_mut("#cache")
                && let Some(Value::Array(contexts)) = cache.get_mut("contexts")
            {
                contexts.push(Value::str("url.site"));
            }

            // buildTitle(): the rendered `title` field (`#is_page_title`):
            // field--node--title.html.twig prints the items inline, the
            // string formatter prints `{{ value|nl2br }}`.
            let label = page
                .node
                .get_value("title", "value")
                .and_then(rupal_database::Value::to_php_string)
                .unwrap_or_default();
            let title = rupal_component::html::escape(&label).replace('\n', "<br />\n");
            let mut object = view::node_object(ctx, &page);
            // The translations of the node with their status
            // (`getTranslationLanguages()`, `access('view')` of each:
            // content_translation's hreflang links).
            let rows = conn
                .fetch_all(
                    "SELECT [langcode], [status] FROM {node_field_data} WHERE [nid] = :nid",
                    &rupal_database::args![":nid" => nid],
                )
                .await
                .map_err(|e| PageError::Setup(e.to_string()))?;
            let mut translations = PhpArray::new();
            for row in &rows {
                let get = |c: &str| {
                    row.columns()
                        .iter()
                        .find(|(k, _)| k == c)
                        .and_then(|(_, v)| v.to_php_string())
                        .unwrap_or_default()
                };
                translations.insert(
                    get("langcode").as_str(),
                    Value::Int(get("status").parse().unwrap_or(0)),
                );
            }
            if let Value::Object(o) = &mut object {
                o.props
                    .insert(view::TRANSLATIONS_PROP, Value::Array(translations));
            }
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: Some(rupal_render::markup::markup_value(&title)),
                parameters: vec![("node".into(), object)],
            })))
        }
    }
}

impl HtmlController for EntityViewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "EntityViewController needs the database".into(),
        ))
    }

    fn main_content_async<'a>(
        &'a self,
        ctx: &'a PageContext,
        conn: &'a rupal_database::Connection,
    ) -> MainContentFuture<'a> {
        Box::pin(async move {
            match self.build(ctx, conn, None).await? {
                ControllerResponse::Page(c) => Ok(*c),
                _ => Err(PageError::Setup("entity view: not a page".into())),
            }
        })
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a std::sync::Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { self.build(ctx, &request.services.conn, Some(request)).await })
    }
}
