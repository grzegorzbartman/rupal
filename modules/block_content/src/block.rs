//! `BlockContentBlock` (`block_content:<uuid>`).
//!
//! The PHP deriver (`Plugin\Derivative\BlockContent`) makes one derivative
//! per reusable content block. Rupal derivers are synchronous and cannot
//! read content, so the block page variant creates the base plugin
//! `block_content` for an unknown `block_content:<uuid>` derivative
//! (`rupal_module_block::CONTENT_DERIVATIVE_BASES`); the plugin reads the
//! UUID from `settings.id`. `build()` returns a request-bound lazy builder
//! that loads the block and renders it through the entity view builder
//! (`BlockContentViewBuilder`: the fields of the view display, no entity
//! template).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_field::entity_view::{
    FieldDisplayDefault, FieldViewInfo, collect_render_display, field_view,
};
use rupal_field::formatter::{FormatterContext, FormatterEnvironment};
use rupal_form::php::{self, t};
use rupal_page::blocks::{
    Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin, DeferredBlockBuild,
};
use rupal_page::hooks::{RequestCallbacks, RequestCallbacksArgs};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::{Element, RenderError};

use crate::form::{arr, bundle_fields, list};

/// The lazy builder that renders a content block (Rupal: PHP builds the
/// entity view inside `BlockContentBlock::build()`).
pub const VIEW_CALLBACK: &str = "rupal_block_content_view";

/// `BlockContentBlock` (`block_content`, derivatives `block_content:<uuid>`).
#[plugin(Block, id = "block_content", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Content block"),
    provider: Cow::Borrowed("block_content"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct BlockContentBlock {
    uuid: String,
    view_mode: String,
}

impl CreatePlugin<Block> for BlockContentBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        let settings = &args.configuration.0;
        let id = settings
            .get("id")
            .map(php::to_str)
            .unwrap_or_else(|| args.plugin_id.to_string());
        let uuid = id
            .split_once(':')
            .map(|(_, d)| d.to_owned())
            .unwrap_or_default();
        let view_mode = settings
            .get("view_mode")
            .map(php::to_str)
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "full".into());
        Ok(Self { uuid, view_mode })
    }
}

impl BlockPlugin for BlockContentBlock {
    /// `BlockContentBlock::build()`: the entity view (built by the lazy
    /// builder with the request's database).
    fn build(&self, _ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let mut args = PhpArray::new();
        args.push(Value::str(&self.uuid));
        args.push(Value::str(&self.view_mode));
        let mut lb = PhpArray::new();
        lb.push(Value::str(VIEW_CALLBACK));
        lb.push(Value::Array(args));
        let mut build = PhpArray::new();
        build.insert("#lazy_builder", Value::Array(lb));
        Ok(Element::from_php(&build)?)
    }

    /// `BlockContentBlock::build()` in the block page variant: the entity
    /// view itself (`elements.content['#block_content']` for the theme's
    /// preprocess and suggestions, umami's `block__bundle__*`), built with
    /// the request's database before the page renders.
    fn deferred_build(&self, _ctx: &PageContext) -> Option<DeferredBlockBuild> {
        let uuid = self.uuid.clone();
        let view_mode = self.view_mode.clone();
        Some(Box::new(move |page, request| {
            Box::pin(async move { build_view(&page, &request, &uuid, &view_mode).await })
        }))
    }

    /// `BlockContentBlock::createPlaceholder()`.
    fn create_placeholder(&self) -> bool {
        true
    }
}

fn items(entity: &ContentEntity, field: &str) -> Vec<PhpArray> {
    entity
        .get(field)
        .iter()
        .map(|item| {
            let mut a = PhpArray::new();
            for (k, v) in item {
                a.insert(
                    k.as_str(),
                    v.to_php_string().map_or(Value::Null, |s| Value::str(&s)),
                );
            }
            a
        })
        .filter(|a| a.iter().any(|(_, v)| !matches!(v, Value::Null)))
        .collect()
}

/// The `#block_content` object of the render array.
fn entity_object(block: &ContentEntity) -> Value {
    let id = block.id().unwrap_or(0);
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&id.to_string()));
    methods.insert("label", Value::str(&crate::form::label_of(block)));
    methods.insert("bundle", Value::str(&block.bundle()));
    methods.insert("getEntityTypeId", Value::str("block_content"));
    methods.insert("isNew", Value::Bool(false));
    let mut props = PhpArray::new();
    props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
    props.insert("id", Value::Int(id));
    props.insert("type", Value::str(&block.bundle()));
    Value::Object(rupal_php_compat::PhpObject {
        class: rupal_php_compat::ClassName::new("Drupal\\block_content\\Entity\\BlockContent"),
        props,
    })
}

/// `BlockContentViewBuilder::view($block, $view_mode)`. `env` answers the
/// entities the fields reference (the media of umami's footer promo block:
/// the node page environment of the loaded block).
///
/// # Errors
///
/// Unported formatters, config errors.
pub fn view(
    ctx: &PageContext,
    block: &ContentEntity,
    view_mode: &str,
    env: &dyn FormatterEnvironment,
) -> Result<PhpArray, PageError> {
    let id = block.id().unwrap_or(0);
    let bundle = block.bundle();
    let langcode = block.langcode();
    let fields = bundle_fields(&ctx.config, &bundle)?;
    let defaults: Vec<FieldDisplayDefault> = fields
        .iter()
        .map(|f| FieldDisplayDefault {
            name: f.name.clone(),
            configurable: true,
            options: PhpArray::new(),
        })
        .collect();
    let display = collect_render_display(
        |name| ctx.config.get(name),
        "block_content",
        &bundle,
        view_mode,
        &defaults,
        &[],
    );
    let object = entity_object(block);
    // getBuildDefaults() without `#theme` (BlockContentViewBuilder).
    let mut contexts = PhpArray::new();
    if ctx.module_exists("layout_builder") {
        contexts.push(Value::str("route.name.is_layout_builder_ui"));
    }
    let mut cache = PhpArray::new();
    cache.insert(
        "tags",
        list(&["block_content_view", &format!("block_content:{id}")]),
    );
    cache.insert("contexts", Value::Array(contexts));
    cache.insert("max-age", Value::Int(-1));
    cache.insert(
        "keys",
        list(&["entity_view", "block_content", &id.to_string(), view_mode]),
    );
    cache.insert("bin", Value::str("render"));
    let mut build = arr(&[
        ("#block_content", object.clone()),
        ("#view_mode", Value::str(view_mode)),
        ("#cache", Value::Array(cache)),
    ]);
    for c in &display.components {
        let Some(def) = fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        if c.formatter.is_none() {
            continue;
        }
        let field_items = items(block, &c.name);
        let info = FieldViewInfo {
            label: def.label.as_deref().unwrap_or_default(),
            field_type: &def.field_type,
            translatable: def.translatable,
            multiple: def.storage.cardinality != 1,
            entity_type: "block_content",
            bundle: &bundle,
            object: &object,
            langcode: &langcode,
            view_mode,
        };
        let fctx = FormatterContext {
            field_type: &def.field_type,
            field_settings: &def.settings,
            item_langcode: &langcode,
            entity_is_new: false,
            env,
        };
        let mut element = field_view(c, &info, fctx, &field_items)
            .map_err(|e| PageError::NotImplemented(e.to_string()))?;
        if !element.is_empty() {
            element.insert("#weight", c.weight.clone());
        }
        build.insert(c.name.as_str(), Value::Array(element));
    }
    // EntityViewBuilder::addContextualLinks(): the `canonical` route
    // (`/admin/content/block/{block_content}`) with the changed time
    // (`_revision` for a non-default revision).
    let mut params = PhpArray::new();
    params.insert("block_content", Value::Int(id));
    let mut link = PhpArray::new();
    link.insert("route_parameters", Value::Array(params));
    if let Some(changed) = block
        .get_value("changed", "value")
        .and_then(DbValue::as_i64)
    {
        let mut metadata = PhpArray::new();
        metadata.insert("changed", Value::Int(changed));
        link.insert("metadata", Value::Array(metadata));
    }
    let key = if block.is_default_revision() {
        "block_content"
    } else {
        "block_content_revision"
    };
    let mut links = PhpArray::new();
    links.insert(key, Value::Array(link));
    build.insert("#contextual_links", Value::Array(links));
    Ok(build)
}

/// The lazy builder: loads the content block by UUID, checks `view` access
/// and renders it.
async fn build_view(
    page: &PageContext,
    req: &ControllerRequest,
    uuid: &str,
    view_mode: &str,
) -> Result<Element, PageError> {
    let conn = &req.services.conn;
    let id = conn
        .fetch_field(
            "SELECT [id] FROM {block_content} WHERE [uuid] = :uuid",
            &rupal_database::args![":uuid" => uuid.to_owned()],
        )
        .await
        .map_err(crate::form::setup)?
        .and_then(|v| v.as_i64());
    let Some(id) = id else {
        // BlockContentBlock::build() without an entity.
        let url = rupal_routing::UrlGenerator::new(
            &req.services.routes,
            rupal_routing::UrlContext::root("http", rupal_page::form::http_host(page)),
        )
        .to_string(&rupal_routing::Url::from_route(
            "block_content.add_page",
            PhpArray::new(),
            PhpArray::new(),
        ))
        .map(|g| g.url)
        .unwrap_or_default();
        let build = arr(&[
            (
                "#markup",
                t(
                    "Block with uuid %uuid does not exist. <a href=\":url\">Add content block</a>.",
                    &[("%uuid", Value::str(uuid)), (":url", Value::str(&url))],
                ),
            ),
            (
                "#access",
                Value::Bool(page.account.has_permission("administer blocks")),
            ),
        ]);
        return Ok(Element::from_php(&build)?);
    };
    // The block with the entities its fields reference (users, terms,
    // files, media), like the node page loader.
    let Some(loaded) =
        // The translation of the content language (`EntityRepository::
        // loadEntityByUuid()` + `getTranslationFromContext()`).
        rupal_module_node::view::load_entity_in(
            conn,
            &page.config,
            "block_content",
            id,
            Some(&page.request.language.content),
        )
        .await?
    else {
        return Ok(Element::new());
    };
    let block = &loaded.node;
    // blockAccess(): `view` access of the entity (published, or the
    // library / unpublished permissions).
    let published = block.get_value("status", "value").and_then(DbValue::as_i64) == Some(1);
    let account = &page.account;
    if !(published
        || account.has_permission("administer block content")
        || account.has_permission("access block library")
        || account.has_permission("view unpublished block content"))
    {
        return Ok(Element::new());
    }
    let validator = rupal_page::path_validator::PagePathValidator::new(page, &req.services.routes);
    let env = rupal_module_node::view::PageEnvironment::new(&loaded, page)
        .with_path_validator(&validator);
    Ok(Element::from_php(&view(page, block, view_mode, &env)?)?)
}

/// The latest version page of a moderated content block
/// (`entity.block_content.latest_version`): the latest revision through the block view builder in `full` with
/// the moderation control.
async fn latest_version(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<rupal_page::controller::ControllerResponse, PageError> {
    if ctx.request.route != "entity.block_content.latest_version" {
        return Err(PageError::NotImplemented(format!(
            "entity view of block_content on {}",
            ctx.request.route
        )));
    }
    let entity =
        rupal_entity_form::moderation::latest_version_entity(ctx, request, "block_content").await?;
    let vid = entity.revision_id().ok_or(PageError::NotFound)?;
    let page = rupal_module_node::view::load_revision(
        &request.services.conn,
        &ctx.config,
        "block_content",
        vid,
        &ctx.request.language.content,
    )
    .await?
    .ok_or(PageError::NotFound)?;
    let validator =
        rupal_page::path_validator::PagePathValidator::new(ctx, &request.services.routes);
    let env =
        rupal_module_node::view::PageEnvironment::new(&page, ctx).with_path_validator(&validator);
    let build = view(ctx, &page.node, "full", &env)?;
    rupal_entity_form::moderation::latest_version_page(ctx, request, &page.node, build).await
}

rupal_page::request_controller!(
    /// `EntityViewController::view()` of content blocks (`_entity_view`
    /// `block_content.full`): the latest version page.
    BlockContentViewController,
    "entity_view.block_content",
    |ctx, request| { latest_version(ctx, request).await }
);

/// Registers the content block lazy builder for this request.
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    let page = Arc::clone(args.ctx);
    let request = Arc::clone(args.request);
    args.callbacks.lazy_builder(VIEW_CALLBACK, move |a| {
        let page = Arc::clone(&page);
        let request = Arc::clone(&request);
        Box::pin(async move {
            let arg = |i: usize| a.get(i).map(php::to_str).unwrap_or_default();
            build_view(&page, &request, &arg(0), &arg(1))
                .await
                .map_err(|e| {
                    let message = match e.not_implemented() {
                        Some(reason) => format!("rupal not implemented: {reason}"),
                        None => e.to_string(),
                    };
                    RenderError::Callback {
                        name: VIEW_CALLBACK.into(),
                        message,
                    }
                })
        })
    });
}
