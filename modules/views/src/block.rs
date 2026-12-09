//! `ViewsBlock` (`views_block:<view>-<display>`): the
//! block display of a view.
//!
//! The PHP deriver (`Plugin\Derivative\ViewsBlock`) makes one derivative
//! per enabled block display. Rupal derivers cannot read config, so the
//! block page variant creates the base plugin `views_block` for an unknown
//! derivative whose view is in the page config (rupal-http loads the views
//! of the placed views blocks); the plugin reads the derivative from
//! `settings.id`. The build runs the view, which needs the database: it is
//! a [`DeferredBlockBuild`] that the page builder runs with the request.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::blocks::{
    Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin, DeferredBlockBuild,
};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::ViewConfig;
use crate::controller::{Built, build_display};

/// `ViewsBlock` (`views_block`).
#[plugin(Block, id = "views_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Views block"),
    provider: Cow::Borrowed("views"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct ViewsBlock {
    view_id: String,
    display_id: String,
    /// `views_label`: overrides the view title.
    views_label: String,
}

impl CreatePlugin<Block> for ViewsBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        let settings = &args.configuration.0;
        let id = settings
            .get("id")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| args.plugin_id.to_string());
        let derivative = id.split_once(':').map(|(_, d)| d).unwrap_or_default();
        let (view_id, display_id) = derivative.split_once('-').unwrap_or((derivative, ""));
        let views_label = settings
            .get("views_label")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        Ok(Self {
            view_id: view_id.to_owned(),
            display_id: display_id.to_owned(),
            views_label,
        })
    }
}

impl ViewsBlock {
    /// The view config of the page (rupal-http loads it for placed blocks).
    fn config(&self, ctx: &PageContext) -> Option<ViewConfig> {
        let data = ctx.config.get(&format!("views.view.{}", self.view_id))?;
        ViewConfig::from_php(data).ok()
    }
}

/// `ViewsBlock::build()`: the arguments of the display. A block has no
/// contexts in Rupal; an argument without a value takes its default
/// argument (`node`: the node of the route) or its default action.
pub(crate) async fn block_arguments(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    config: &ViewConfig,
    display_id: &str,
) -> Vec<String> {
    let Some(display) = config.display(display_id) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    for (_, a) in display.option_array("arguments").iter() {
        let Value::Array(a) = a else { continue };
        let text = |k: &str| {
            a.get(k)
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default()
        };
        if text("default_action") != "default" {
            break;
        }
        let node = ctx
            .request
            .raw_parameters
            .iter()
            .find(|(k, _)| k == "node")
            .map(|(_, v)| v.clone());
        let options = match a.get("default_argument_options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let flag = |k: &str| options.get(k).is_some_and(rupal_typed_data::php::to_bool);
        let value = match text("default_argument_type").as_str() {
            // ArgumentDefault `node` (`Node::getArgument()`): the `node`
            // route parameter when it is a node.
            "node" => node,
            // ArgumentDefault `taxonomy_tid` (`Tid::getArgument()`) with the
            // `node` option and no `limit`: the terms of the node's
            // taxonomy reference fields, joined by `anyall`.
            "taxonomy_tid" if flag("node") && !flag("limit") => {
                match node.as_deref().and_then(|n| n.parse::<i64>().ok()) {
                    Some(nid) => {
                        let anyall = options
                            .get("anyall")
                            .and_then(rupal_typed_data::php::to_string)
                            .unwrap_or_else(|| ",".into());
                        node_term_ids(ctx, conn, nid).await.map(|ids| {
                            ids.iter()
                                .map(i64::to_string)
                                .collect::<Vec<_>>()
                                .join(&anyall)
                        })
                    }
                    None => None,
                }
            }
            _ => None,
        };
        match value {
            Some(v) => args.push(v),
            None => break,
        }
    }
    args
}

/// A column of a result row as text.
fn column(row: &rupal_database::Row, name: &str) -> String {
    row.columns()
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| v.to_php_string())
        .unwrap_or_default()
}

/// The IDs of the existing terms that the node references in its taxonomy
/// reference fields (`entity_reference` to `taxonomy_term`), field by
/// field in `getFieldDefinitions()` order (bundle fields by name), delta
/// order, each once: `$node->{$field}->referencedEntities()` of the
/// translation in the content language (else the default translation).
async fn node_term_ids(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    nid: i64,
) -> Option<Vec<i64>> {
    let rows = conn
        .fetch_all(
            "SELECT [type], [langcode], [default_langcode] FROM {node_field_data} WHERE [nid] = :nid",
            &rupal_database::args![":nid" => nid],
        )
        .await
        .ok()?;
    let mut bundle = String::new();
    let mut langcode = String::new();
    let mut default_langcode = String::new();
    for row in &rows {
        let lang = column(row, "langcode");
        if column(row, "default_langcode") == "1" {
            default_langcode.clone_from(&lang);
        }
        let wanted = lang == ctx.request.language.content;
        if wanted || (langcode.is_empty() && column(row, "default_langcode") == "1") {
            bundle = column(row, "type");
            langcode = lang;
        }
    }
    if bundle.is_empty() {
        return None;
    }
    let prefix = format!("field.field.node.{bundle}.");
    // (field name, translatable): untranslatable fields keep their rows in
    // the default language only (`SqlContentEntityStorage::
    // saveToDedicatedTables()`).
    let mut fields: Vec<(String, bool)> = Vec::new();
    for (_, field) in ctx.config.with_prefix(&prefix) {
        let name = field
            .get("field_name")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        let storage = format!("field.storage.node.{name}");
        let is_term_reference = ctx.config.string(&storage, &["type"]).as_deref()
            == Some("entity_reference")
            && ctx
                .config
                .string(&storage, &["settings", "target_type"])
                .as_deref()
                == Some("taxonomy_term");
        if is_term_reference {
            let translatable = field
                .get("translatable")
                .is_none_or(rupal_typed_data::php::to_bool)
                && ctx
                    .config
                    .value(&storage, &["translatable"])
                    .is_none_or(rupal_typed_data::php::to_bool);
            fields.push((name, translatable));
        }
    }
    let mut ids: Vec<i64> = Vec::new();
    for (name, translatable) in fields {
        let field_langcode = if translatable || default_langcode.is_empty() {
            langcode.clone()
        } else {
            default_langcode.clone()
        };
        let sql = format!(
            "SELECT f.[{name}_target_id] AS tid FROM {{node__{name}}} f INNER JOIN {{taxonomy_term_data}} t ON t.[tid] = f.[{name}_target_id] WHERE f.[entity_id] = :nid AND f.[deleted] = 0 AND f.[langcode] = :langcode ORDER BY f.[delta]"
        );
        let rows = conn
            .fetch_all(
                &sql,
                &rupal_database::args![":nid" => nid, ":langcode" => field_langcode],
            )
            .await
            .ok()?;
        for row in &rows {
            if let Ok(id) = column(row, "tid").parse::<i64>()
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    Some(ids)
}

/// The view output of the block (`buildRenderable()` +
/// `View::preRenderViewElement()` + the title).
async fn build(
    page: Arc<PageContext>,
    request: Arc<ControllerRequest>,
    view_id: String,
    display_id: String,
    views_label: String,
) -> Result<Element, PageError> {
    render_view(&page, &request, &view_id, &display_id, &views_label, false).await
}

/// The [`rupal_page::PagePreload`] key of umami's related recipes.
pub const RELATED_RECIPES: &str = "umami.related_recipes";

/// umami `preprocessNodeRecipeFull()`: `$view->buildRenderable(
/// 'related_recipes_block')` + `View::preRenderViewElement()` (no
/// `view_build` for an empty result: `Block::execute()` with
/// `block_hide_empty`), on umami's full recipe pages only.
fn related_recipes<'a>(
    ctx: &'a PageContext,
    request: &'a Arc<ControllerRequest>,
) -> rupal_page::PreloadFuture<'a> {
    Box::pin(async move {
        let recipe = ctx.theme == rupal_page::umami::THEME
            && ctx.request.route == "entity.node.canonical"
            && ctx.config.get("views.view.related_recipes").is_some()
            && matches!(
                ctx.request.parameters.iter().find(|(k, _)| k == "node"),
                Some((_, Value::Object(n)))
                    if n.prop("type").and_then(rupal_typed_data::php::to_string).as_deref() == Some("recipe")
            );
        if !recipe {
            return Ok(None);
        }
        let el = render_view(
            ctx,
            request,
            "related_recipes",
            "related_recipes_block",
            "",
            true,
        )
        .await?;
        Ok(Some(Value::Array(el.to_php())))
    })
}

inventory::submit! {
    rupal_page::PagePreload { name: RELATED_RECIPES, run: related_recipes }
}

/// `$view->getTitle()` of a display (its `title` option, else the default
/// display's).
pub fn display_title(ctx: &PageContext, view_id: &str, display_id: &str) -> Option<String> {
    let config = ctx
        .config
        .get(&format!("views.view.{view_id}"))
        .and_then(|d| ViewConfig::from_php(d).ok())?;
    config
        .display(display_id)?
        .option("title")
        .and_then(rupal_typed_data::php::to_string)
}

/// The block output of a view display (`embed`: the output of
/// `buildRenderable()` outside a block: no title).
async fn render_view(
    page: &PageContext,
    request: &Arc<ControllerRequest>,
    view_id: &str,
    display_id: &str,
    views_label: &str,
    embed: bool,
) -> Result<Element, PageError> {
    let (view_id, display_id, views_label) = (
        view_id.to_owned(),
        display_id.to_owned(),
        views_label.to_owned(),
    );
    let config = page
        .config
        .get(&format!("views.view.{view_id}"))
        .and_then(|d| ViewConfig::from_php(d).ok())
        .ok_or_else(|| PageError::Setup(format!("view {view_id} does not exist")))?;
    // An argument with a default argument type other than `node` (or the
    // `node` type without a node) is not ported.
    let args = block_arguments(page, &request.services.conn, &config, &display_id).await;
    if let Some(display) = config.display(&display_id) {
        let wanted = display
            .option_array("arguments")
            .iter()
            .filter(|(_, a)| {
                matches!(a, Value::Array(a) if a.get("default_action").and_then(rupal_typed_data::php::to_string).as_deref() == Some("default"))
            })
            .count();
        if wanted > args.len() {
            return Err(PageError::NotImplemented(format!(
                "views block {view_id}-{display_id}: default argument"
            )));
        }
    }
    let built = build_display(page, request, &view_id, &display_id, args.clone()).await?;
    let b = match built {
        Built::Display(b) => *b,
        Built::Response(_) => {
            return Err(PageError::NotImplemented(format!(
                "views block {view_id}-{display_id} with a response"
            )));
        }
    };
    let cache = b.element.get("#cache").cloned().unwrap_or(Value::Null);
    // Block::execute(): no output for an empty result with
    // `block_hide_empty`; ViewsBlock::build() then returns `#cache` only.
    if b.hide_empty && !b.has_rows {
        let mut out = PhpArray::new();
        out.insert("#cache", cache);
        return Ok(Element::from_php(&out)?);
    }
    let mut arguments = PhpArray::new();
    for a in &args {
        arguments.push(Value::str(a));
    }
    let mut b = b;
    // ViewsBlockBase::addContextualLinks(): views_add_contextual_links()
    // at `location=block` with views_ui's `entity.view.edit_form` link (as
    // the page display's, controller.rs).
    let contextual = !embed
        && b.show_admin_links
        && b.display_plugin == "block"
        && page.module_exists("contextual")
        && page.module_exists("views_ui");
    if contextual && page.account.has_permission("access contextual links") {
        let cid = format!(
            "entity.view.edit_form:view={view_id}:location=block&name={view_id}&display_id={display_id}&langcode={}",
            page.request.language.url
        );
        if let Some(Value::Array(vars)) = b.element.get_mut("#view") {
            vars.insert("contextual_id", Value::str(&cid));
        }
    }
    let mut class = PhpArray::new();
    class.push(Value::str("views-element-container"));
    let mut attributes = PhpArray::new();
    attributes.insert("class", Value::Array(class));
    let mut wrappers = PhpArray::new();
    wrappers.push(Value::str("container"));
    let mut out = PhpArray::new();
    out.insert("#type", Value::str("view"));
    out.insert("#name", Value::str(&view_id));
    out.insert("#display_id", Value::str(&display_id));
    out.insert("#arguments", Value::Array(arguments));
    out.insert("#embed", Value::Bool(false));
    out.insert("#cache", cache);
    out.insert("#view_id", Value::str(&view_id));
    out.insert(
        "#view_display_show_admin_links",
        Value::Bool(b.show_admin_links),
    );
    out.insert("#view_display_plugin_id", Value::str(&b.display_plugin));
    out.insert("#pre_rendered", Value::Bool(true));
    out.insert("view_build", Value::Array(b.element));
    out.insert("#attributes", Value::Array(attributes));
    out.insert("#theme_wrappers", Value::Array(wrappers));
    // `views_label` overrides the view title; the block label is the title.
    let title = if views_label.is_empty() {
        b.title
    } else {
        views_label
    };
    if !embed && !title.is_empty() {
        let mut tags = PhpArray::new();
        for t in rupal_component::xss::HTML_TAGS {
            tags.push(Value::str(t));
        }
        let mut t = PhpArray::new();
        t.insert("#markup", Value::str(&title));
        t.insert("#allowed_tags", Value::Array(tags));
        out.insert("#title", Value::Array(t));
    }
    Ok(Element::from_php(&out)?)
}

impl BlockPlugin for ViewsBlock {
    /// `ViewsBlockBase::blockAccess()`: `$view->access($display_id)` (the
    /// `perm` and `none` access plugins).
    fn access(&self, ctx: &PageContext) -> bool {
        let Some(config) = self.config(ctx) else {
            return false;
        };
        let Some(display) = config.display(&self.display_id) else {
            return false;
        };
        let access = display.option_array("access");
        match access
            .get("type")
            .and_then(rupal_typed_data::php::to_string)
            .as_deref()
        {
            Some("perm") => {
                let perm = match access.get("options") {
                    Some(Value::Array(o)) => o
                        .get("perm")
                        .and_then(rupal_typed_data::php::to_string)
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                ctx.account.has_permission(&perm)
            }
            _ => true,
        }
    }

    fn build(&self, _ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        Err(PageError::NotImplemented(
            "views block without the request".into(),
        ))
    }

    fn deferred_build(&self, _ctx: &PageContext) -> Option<DeferredBlockBuild> {
        let view_id = self.view_id.clone();
        let display_id = self.display_id.clone();
        let views_label = self.views_label.clone();
        Some(Box::new(move |page, request| {
            Box::pin(build(page, request, view_id, display_id, views_label))
        }))
    }

    /// `ViewsBlockBase::getCacheContexts()`: the display's cache metadata.
    fn page_cache_contexts(&self, ctx: &PageContext) -> Vec<String> {
        let Some(config) = self.config(ctx) else {
            return Vec::new();
        };
        let Some(display) = config.display(&self.display_id) else {
            return Vec::new();
        };
        match display.cache_metadata().get("contexts") {
            Some(Value::Array(c)) => c
                .iter()
                .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// `ViewsBlockBase::createPlaceholder()`.
    fn create_placeholder(&self) -> bool {
        true
    }
}
