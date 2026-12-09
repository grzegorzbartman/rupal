//! Rendering an entity with Layout Builder:
//! `LayoutBuilderEntityViewDisplay::buildSections()` →
//! `SectionStorageManager::findByContext()` (overrides, then defaults) →
//! `Section::toRenderArray()` → `SectionComponent::toRenderArray()`
//! (`BlockComponentRenderArray::onBuildRender()`), and the block plugins
//! `field_block`, `extra_field_block`, `inline_block`, `block_content` with
//! the entity context. Other block plugins are made by the block plugin
//! manager.

use std::collections::HashMap;

use rupal_database::{Connection, Value as DbValue};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_field::definitions::{FieldConfigSet, field_definitions};
use rupal_field::entity_view::{DisplayComponent, FieldDisplayDefault, collect_render_display};
use rupal_module_layout_discovery::{Layout, LayoutConfiguration};
use rupal_module_node::view::{self as node_view, NodePage, PageEnvironment};
use rupal_page::blocks::{Block, BlockBuildContext, BlockConfiguration};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use rupal_render::Element;

use crate::section::{Section, SectionComponent};
use crate::storage::{self, SectionList};

/// The PHP class of content block objects in render arrays.
pub const BLOCK_CONTENT_CLASS: &str = "Drupal\\block_content\\Entity\\BlockContent";

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn str_list(items: &[String]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// A loaded content block with what its view needs.
struct LoadedBlock {
    page: NodePage,
}

/// The entities that the components of the sections reference, loaded
/// before the (synchronous) build.
#[derive(Default)]
struct Loaded {
    /// Inline blocks by `block_revision_id`.
    revisions: HashMap<String, LoadedBlock>,
    /// Reusable blocks by UUID.
    uuids: HashMap<String, LoadedBlock>,
}

fn field_set(ctx: &PageContext) -> Result<FieldConfigSet, PageError> {
    FieldConfigSet::from_config(
        ctx.config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(setup)
}

async fn load_block(
    conn: &Connection,
    ctx: &PageContext,
    id: i64,
) -> Result<Option<LoadedBlock>, PageError> {
    let t = rupal_entity::entity_type::entity_type("block_content")
        .ok_or_else(|| PageError::Setup("no block_content entity type".into()))?;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(setup)?;
    let Some(entity) = storage.load_entity(id).await.map_err(setup)? else {
        return Ok(None);
    };
    let fields =
        field_definitions("block_content", &entity.bundle(), &field_set(ctx)?).map_err(setup)?;
    Ok(Some(LoadedBlock {
        page: NodePage {
            node: entity,
            fields,
            users: HashMap::new(),
            terms: HashMap::new(),
            files: HashMap::new(),
            media: HashMap::new(),
            nodes: HashMap::new(),
            editor_files: HashMap::new(),
        },
    }))
}

async fn id_by(
    conn: &Connection,
    sql: &str,
    key: &str,
    value: DbValue,
) -> Result<Option<i64>, PageError> {
    let v = conn
        .fetch_field(sql, &rupal_database::args![key => value])
        .await
        .map_err(setup)?;
    Ok(v.and_then(|v| v.as_i64()))
}

async fn load_referenced(
    conn: &Connection,
    ctx: &PageContext,
    sections: &[Section],
) -> Result<Loaded, PageError> {
    let mut loaded = Loaded::default();
    for c in sections.iter().flat_map(|s| s.components.iter()) {
        let plugin = c.plugin_id();
        if plugin.starts_with("inline_block:") {
            let rid = text(c.configuration.get("block_revision_id"));
            let Ok(rid_int) = rid.parse::<i64>() else {
                continue;
            };
            // The revision must be the block's current revision (Rupal loads
            // default revisions only).
            let id = id_by(
                conn,
                "SELECT [id] FROM {block_content} WHERE [revision_id] = :rid",
                ":rid",
                DbValue::Int(rid_int),
            )
            .await?;
            if let Some(id) = id
                && let Some(b) = load_block(conn, ctx, id).await?
            {
                loaded.revisions.insert(rid, b);
            }
        } else if let Some(uuid) = plugin.strip_prefix("block_content:") {
            let id = id_by(
                conn,
                "SELECT [id] FROM {block_content} WHERE [uuid] = :uuid",
                ":uuid",
                DbValue::Str(uuid.to_owned()),
            )
            .await?;
            if let Some(id) = id
                && let Some(b) = load_block(conn, ctx, id).await?
            {
                loaded.uuids.insert(uuid.to_owned(), b);
            }
        }
    }
    Ok(loaded)
}

/// The lazy builder `LayoutBuilderEntityViewDisplay::buildSections`
/// (arguments: entity type, ID, display ID, view mode): the `_layout_builder`
/// element of the entity build.
///
/// # Errors
///
/// Database errors, invalid section data, unported blocks.
pub async fn build_sections(
    ctx: &PageContext,
    conn: &Connection,
    args: &[Value],
) -> Result<Element, PageError> {
    let arg = |i: usize| text(args.get(i));
    let (entity_type, id, display_id, view_mode) = (arg(0), arg(1), arg(2), arg(3));
    if entity_type != "node" {
        return Err(PageError::NotImplemented(format!(
            "layout builder sections of {entity_type}"
        )));
    }
    let nid: i64 = id
        .parse()
        .map_err(|_| PageError::Setup(format!("invalid node ID {id}")))?;
    let page = node_view::load(conn, &ctx.config, nid)
        .await?
        .ok_or_else(|| PageError::Setup(format!("node {nid} vanished")))?;
    let display_name = format!("core.entity_view_display.{display_id}");
    let display = ctx
        .config
        .get(&display_name)
        .ok_or_else(|| PageError::Setup(format!("no {display_name}")))?;
    let list = storage::find(display, &display_name, &page.node).map_err(setup)?;
    let loaded = load_referenced(conn, ctx, &list.sections).await?;
    // The `view_mode` context of the sections is the display's mode
    // (`getContextsForEntity()`: `$this->getMode()`).
    let display_mode = display_id
        .rsplit('.')
        .next()
        .unwrap_or("default")
        .to_owned();
    let modes = Modes {
        requested: &view_mode,
        display: &display_mode,
    };
    let build = build_list(ctx, &page, &list, &loaded, modes)?;
    Ok(Element::from_php(&build)?)
}

fn build_list(
    ctx: &PageContext,
    page: &NodePage,
    list: &SectionList,
    loaded: &Loaded,
    modes: Modes<'_>,
) -> Result<PhpArray, PageError> {
    let snapshot = rupal_kernel::RequestContext::with(|c| std::sync::Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("no request context".into()))?;
    let object = node_view::node_object(ctx, page);
    let env = PageEnvironment::new(page, ctx);
    let builder = ComponentBuilder {
        ctx,
        page,
        env: &env,
        object: &object,
        loaded,
        view_mode: modes.requested,
        display_mode: modes.display,
        snapshot: &snapshot,
        preview: false,
    };
    let mut build = PhpArray::new();
    for (delta, section) in list.sections.iter().enumerate() {
        let section_build = builder.section(section)?;
        build.insert(
            i64::try_from(delta).unwrap_or(i64::MAX),
            Value::Array(section_build),
        );
    }
    // `$cacheability->applyTo($build)`: the storages' dependencies.
    let mut cache = PhpArray::new();
    cache.insert("contexts", Value::Array(PhpArray::new()));
    cache.insert("tags", str_list(&list.cache_tags));
    cache.insert("max-age", Value::Int(-1));
    build.insert("#cache", Value::Array(cache));
    Ok(build)
}

/// `Section::toRenderArray($contexts, TRUE)` of each section: the preview
/// builds of the Layout Builder UI.
/// Every block is shown (access is allowed in preview), with
/// `data-layout-content-preview-placeholder-label` and the placeholder of
/// an empty field or extra field.
///
/// # Errors
///
/// Database errors, unknown layouts, unported blocks.
pub async fn preview_sections(
    ctx: &PageContext,
    conn: &Connection,
    page: &NodePage,
    sections: &[Section],
    display_mode: &str,
) -> Result<Vec<PhpArray>, PageError> {
    let loaded = load_referenced(conn, ctx, sections).await?;
    let snapshot = rupal_kernel::RequestContext::with(|c| std::sync::Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("no request context".into()))?;
    let object = node_view::node_object(ctx, page);
    let env = PageEnvironment::new(page, ctx);
    let builder = ComponentBuilder {
        ctx,
        page,
        env: &env,
        object: &object,
        loaded: &loaded,
        view_mode: display_mode,
        display_mode,
        snapshot: &snapshot,
        preview: true,
    };
    sections.iter().map(|s| builder.section(s)).collect()
}

/// The view modes of one build.
#[derive(Clone, Copy)]
struct Modes<'a> {
    requested: &'a str,
    display: &'a str,
}

struct ComponentBuilder<'a> {
    ctx: &'a PageContext,
    page: &'a NodePage,
    env: &'a PageEnvironment<'a>,
    object: &'a Value,
    loaded: &'a Loaded,
    /// The requested view mode (the entity build's links).
    view_mode: &'a str,
    /// The display's mode: the `view_mode` context of the blocks.
    display_mode: &'a str,
    snapshot: &'a rupal_kernel::RegistrySnapshot,
    /// `$in_preview` (the Layout Builder UI).
    preview: bool,
}

/// `Element::isEmpty()`: no children and no properties other than `#cache`.
fn is_empty(a: &PhpArray) -> bool {
    a.iter()
        .all(|(k, _)| matches!(k, ArrayKey::Str(s) if s.as_slice() == b"#cache"))
}

/// `BlockPluginTrait::setConfiguration()`: the base defaults (`id`,
/// `label`, `label_display`, `provider`) merged under the configuration.
fn block_configuration(plugin_id: &str, provider: &str, configuration: &PhpArray) -> PhpArray {
    let mut c = PhpArray::new();
    c.insert("id", Value::str(plugin_id));
    c.insert("label", Value::str(""));
    c.insert("label_display", Value::str("visible"));
    c.insert("provider", Value::str(provider));
    for (k, v) in configuration.iter() {
        c.insert(k.clone(), v.clone());
    }
    c
}

impl ComponentBuilder<'_> {
    /// `Section::toRenderArray()`: the layout build of the section's
    /// components by region.
    fn section(&self, section: &Section) -> Result<PhpArray, PageError> {
        let layouts = self.snapshot.plugins::<Layout>();
        let mut regions = PhpArray::new();
        for c in &section.components {
            if let Some(output) = self.component(c)? {
                let region = match regions.get_mut(c.region.as_str()) {
                    Some(Value::Array(r)) => r,
                    _ => {
                        regions.insert(c.region.as_str(), Value::Array(PhpArray::new()));
                        match regions.get_mut(c.region.as_str()) {
                            Some(Value::Array(r)) => r,
                            _ => continue,
                        }
                    }
                };
                region.insert(c.uuid.as_str(), Value::Array(output));
            }
        }
        let definition = layouts.get_definition(&section.layout_id)?;
        let layout = layouts.create_instance(
            &section.layout_id,
            LayoutConfiguration(section.layout_settings.clone()),
        )?;
        let mut build = layout.build(&section.layout_id, &definition.definition, &regions);
        if self.preview {
            build.insert("#in_preview", Value::Bool(true));
        }
        build.insert("#entity", self.object.clone());
        Ok(build)
    }

    /// The label of a field of the entity (`getFieldDefinition()->getLabel()`).
    fn field_label(&self, field: &str) -> String {
        self.page
            .fields
            .iter()
            .find(|f| f.name == field)
            .and_then(|f| f.label.clone())
            .unwrap_or_else(|| field.to_owned())
    }

    /// `SectionComponent::toRenderArray()`: `None` when the block is not
    /// shown (no access, empty content).
    fn component(&self, c: &SectionComponent) -> Result<Option<PhpArray>, PageError> {
        let Some(mut build) = self.component_build(c)? else {
            return Ok(None);
        };
        if self.preview {
            // `AccessResult::allowed()->setCacheMaxAge(0)` of the preview.
            let mut cache = match build.get("#cache") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            cache.insert("max-age", Value::Int(0));
            build.insert("#cache", Value::Array(cache));
        }
        Ok(Some(build))
    }

    /// The preview part of `BlockComponentRenderArray::onBuildRender()`:
    /// the placeholder label and, for the empty content of a block with a
    /// preview fallback (field blocks), the placeholder markup.
    fn preview_build(build: &mut PhpArray, fallback: &str, field_fallback: bool, empty: bool) {
        let label = if field_fallback {
            fallback.to_owned()
        } else {
            t_str("\"@block\" block", &[("@block", fallback)])
        };
        if !matches!(build.get("#attributes"), Some(Value::Array(_))) {
            build.insert("#attributes", Value::Array(PhpArray::new()));
        }
        if let Some(Value::Array(attributes)) = build.get_mut("#attributes") {
            attributes.insert(
                "data-layout-content-preview-placeholder-label",
                Value::str(&label),
            );
        }
        if empty
            && field_fallback
            && let Some(Value::Array(content)) = build.get_mut("content")
        {
            content.insert("#markup", placeholder_markup(fallback));
        }
    }

    fn component_build(&self, c: &SectionComponent) -> Result<Option<PhpArray>, PageError> {
        let plugin_id = c.plugin_id();
        let (base, derivative) = match plugin_id.split_once(':') {
            Some((b, d)) => (b.to_owned(), Some(d.to_owned())),
            None => (plugin_id.clone(), None),
        };
        let field_name = derivative
            .as_deref()
            .and_then(|d| d.rsplit(':').next())
            .unwrap_or_default()
            .to_owned();
        let (content, provider, keep_empty) = match base.as_str() {
            "field_block" => (
                self.field_block(c, derivative.as_deref())?,
                "layout_builder",
                self.preview,
            ),
            "extra_field_block" if self.preview => {
                if field_name != "links" {
                    return Ok(None);
                }
                // `ExtraFieldBlock::build()`: the placeholder (the UI does
                // not run `hook_entity_view_alter()`).
                let mut content = PhpArray::new();
                content.insert(
                    "#extra_field_placeholder_field_name",
                    Value::str(&field_name),
                );
                content.insert("#markup", placeholder_markup(&self.extra_field_fallback()));
                (content, "layout_builder", true)
            }
            "extra_field_block" => match self.extra_field_block(derivative.as_deref()) {
                Some(content) => (content, "layout_builder", true),
                None => return Ok(None),
            },
            "inline_block" => {
                let rid = text(c.configuration.get("block_revision_id"));
                let content = match self.loaded.revisions.get(&rid) {
                    Some(b) if self.preview || self.block_access(b) => {
                        self.block_content_view(b, c)?
                    }
                    Some(_) => return Ok(None),
                    None => PhpArray::new(),
                };
                (content, "layout_builder", false)
            }
            "block_content" => {
                let uuid = derivative.clone().unwrap_or_default();
                let content = match self.loaded.uuids.get(&uuid) {
                    Some(b) if self.preview || self.block_access(b) => {
                        self.block_content_view(b, c)?
                    }
                    Some(_) => return Ok(None),
                    // No such block: the block plugin manager has no
                    // derivative for it and makes the `broken` fallback
                    // plugin (`Broken::build()`: a message for
                    // `administer blocks`).
                    None => return Ok(self.broken(c)),
                };
                (content, "block_content", false)
            }
            _ => return self.plugin_component(c, &plugin_id, &base, derivative),
        };
        let empty = is_empty(&content);
        if empty && !keep_empty {
            return Ok(None);
        }
        let configuration = block_configuration(&plugin_id, provider, &c.configuration);
        let label = text(configuration.get("label"));
        let mut build = block_build(
            c,
            configuration,
            &plugin_id,
            &base,
            derivative,
            content,
            base != "inline_block",
            self.preview,
        );
        if self.preview {
            match base.as_str() {
                "field_block" => Self::preview_build(
                    &mut build,
                    &field_fallback(&self.field_label(&field_name)),
                    true,
                    empty,
                ),
                "extra_field_block" => {
                    Self::preview_build(&mut build, &self.extra_field_fallback(), true, false);
                }
                _ => Self::preview_build(&mut build, &label, false, false),
            }
        }
        Ok(Some(build))
    }

    /// The preview fallback of the node `links` extra field.
    fn extra_field_fallback(&self) -> String {
        field_fallback(&t_str("Links", &[]))
    }

    /// `BlockContentAccessControlHandler::checkAccess($block, 'view')`:
    /// published, or one of the permissions that show unpublished blocks.
    /// A non-reusable block also depends on the layout entity's view access,
    /// which the page has already checked.
    fn block_access(&self, b: &LoadedBlock) -> bool {
        let published = b
            .page
            .node
            .get_value("status", "value")
            .and_then(DbValue::as_i64)
            == Some(1);
        let account = &self.ctx.account;
        published
            || [
                "administer block content",
                "access block library",
                "view unpublished block content",
            ]
            .iter()
            .any(|p| account.has_permission(p))
    }

    /// The `broken` fallback block (`Drupal\Core\Block\Plugin\Block\Broken`)
    /// for a component whose plugin does not exist: the component's
    /// configuration, plugin ID `broken`.
    fn broken(&self, c: &SectionComponent) -> Option<PhpArray> {
        if !self.ctx.account.has_permission("administer blocks") {
            return None;
        }
        let mut message = PhpArray::new();
        message.insert(
            "#markup",
            Value::str(
                "This block is broken or missing. You may be missing content or you might need to install the original module.",
            ),
        );
        let mut content = PhpArray::new();
        content.insert("message", Value::Array(message));
        let configuration = block_configuration("broken", "core", &c.configuration);
        Some(block_build(
            c,
            configuration,
            "broken",
            "broken",
            None,
            content,
            true,
            self.preview,
        ))
    }

    /// `FieldBlock::build()` (with `blockAccess()`: an empty field is no block).
    fn field_block(
        &self,
        c: &SectionComponent,
        derivative: Option<&str>,
    ) -> Result<PhpArray, PageError> {
        let field = derivative
            .and_then(|d| d.rsplit(':').next())
            .unwrap_or_default();
        if self.page.node.get(field).is_empty() {
            return Ok(PhpArray::new());
        }
        let formatter = match c.configuration.get("formatter") {
            Some(Value::Array(f)) => f.clone(),
            _ => PhpArray::new(),
        };
        let formatter_id = text(formatter.get("type"));
        let stored = match formatter.get("settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let settings = rupal_field::formatter::settings(&formatter_id, &stored).unwrap_or(stored);
        let mut third_party = match formatter.get("third_party_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut lb = PhpArray::new();
        lb.insert("view_mode", Value::str(self.display_mode));
        third_party.insert("layout_builder", Value::Array(lb));
        let label = match formatter.get("label") {
            Some(v) => text(Some(v)),
            None => "above".to_owned(),
        };
        let component = DisplayComponent {
            name: field.to_owned(),
            formatter: Some(formatter_id),
            label,
            settings,
            third_party_settings: third_party,
            weight: Value::Int(0),
            region: "content".to_owned(),
        };
        // `$items->view($display_options)`: a display of the `_custom` mode.
        let Some(view) = node_view::field_element(self.env, self.object, &component, "_custom")?
        else {
            return Ok(PhpArray::new());
        };
        let mut build = PhpArray::new();
        if !is_empty(&view) {
            build.push(Value::Array(view));
        }
        Ok(build)
    }

    /// `ExtraFieldBlock::build()` with layout_builder's
    /// `hook_entity_view_alter()` replacement: the extra field's build from
    /// the entity view (node `links`), or an empty array. `None` for an
    /// unknown extra field.
    fn extra_field_block(&self, derivative: Option<&str>) -> Option<PhpArray> {
        let name = derivative.and_then(|d| d.rsplit(':').next())?;
        if name != "links" {
            return None;
        }
        let display = node_view::render_display(self.ctx, self.page, self.view_mode);
        Some(match display.component("links") {
            Some(c) => {
                let mut el = node_view::links_element(
                    self.page.node.id().unwrap_or(0),
                    self.view_mode,
                    &self.page.node.langcode(),
                );
                el.insert("#weight", c.weight.clone());
                el
            }
            None => PhpArray::new(),
        })
    }

    /// `BlockContentViewBuilder::view($block, $view_mode)`.
    fn block_content_view(
        &self,
        b: &LoadedBlock,
        c: &SectionComponent,
    ) -> Result<PhpArray, PageError> {
        let entity: &ContentEntity = &b.page.node;
        let id = entity.id().unwrap_or(0);
        let bundle = entity.bundle();
        let view_mode = match c.configuration.get("view_mode") {
            Some(v) => text(Some(v)),
            None => "full".to_owned(),
        };
        let mut props = PhpArray::new();
        props.insert("id", Value::Int(id));
        props.insert("type", Value::str(&bundle));
        let object = Value::Object(PhpObject {
            class: ClassName::new(BLOCK_CONTENT_CLASS),
            props,
        });
        let mut cache = PhpArray::new();
        cache.insert(
            "tags",
            str_list(&[
                "block_content_view".to_owned(),
                format!("block_content:{id}"),
            ]),
        );
        cache.insert(
            "contexts",
            str_list(&["route.name.is_layout_builder_ui".to_owned()]),
        );
        cache.insert("max-age", Value::Int(-1));
        let mut build = PhpArray::new();
        build.insert("#block_content", object.clone());
        build.insert("#view_mode", Value::str(&view_mode));
        build.insert("#cache", Value::Array(cache));
        let defaults: Vec<FieldDisplayDefault> = b
            .page
            .fields
            .iter()
            .map(|f| FieldDisplayDefault {
                name: f.name.clone(),
                configurable: true,
                options: PhpArray::new(),
            })
            .collect();
        let display = collect_render_display(
            |name| self.ctx.config.get(name),
            "block_content",
            &bundle,
            &view_mode,
            &defaults,
            &[],
        );
        let env = PageEnvironment::new(&b.page, self.ctx);
        for dc in &display.components {
            let Some(mut element) = node_view::field_element(&env, &object, dc, &view_mode)? else {
                continue;
            };
            if !element.is_empty() {
                element.insert("#weight", dc.weight.clone());
            }
            build.insert(dc.name.as_str(), Value::Array(element));
        }
        Ok(build)
    }

    /// Any other block plugin, made by the block plugin manager (no
    /// entity context).
    fn plugin_component(
        &self,
        c: &SectionComponent,
        plugin_id: &str,
        base: &str,
        derivative: Option<String>,
    ) -> Result<Option<PhpArray>, PageError> {
        let manager = self.snapshot.plugins::<Block>();
        let definition = manager.get_definition(plugin_id)?;
        let plugin =
            manager.create_instance(plugin_id, BlockConfiguration(c.configuration.clone()))?;
        if !self.preview && !plugin.access(self.ctx) {
            return Ok(None);
        }
        let mut none = None;
        let mut bctx = BlockBuildContext {
            page: self.ctx,
            main_content: &mut none,
            title: &Value::Null,
        };
        let mut content = plugin.build(&mut bctx)?.to_php();
        let contexts = plugin.cache_contexts();
        if !contexts.is_empty() {
            let mut cache = match content.get("#cache") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let mut list = match cache.get("contexts") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            for x in contexts {
                list.push(Value::str(&x));
            }
            cache.insert("contexts", Value::Array(list));
            content.insert("#cache", Value::Array(cache));
        }
        if is_empty(&content) {
            return Ok(None);
        }
        let configuration =
            block_configuration(plugin_id, &definition.definition.provider, &c.configuration);
        // `BlockPluginTrait::label()`: the configured label, else the
        // definition's admin label.
        let mut label = text(configuration.get("label"));
        if label.is_empty() {
            label = t_str(&definition.definition.admin_label, &[]);
        }
        let mut build = block_build(
            c,
            configuration,
            plugin_id,
            base,
            derivative,
            content,
            true,
            self.preview,
        );
        if self.preview {
            Self::preview_build(&mut build, &label, false, false);
        }
        Ok(Some(build))
    }
}

/// `t()` as a string.
fn t_str(s: &str, args: &[(&str, &str)]) -> String {
    let args: Vec<(&str, Value)> = args.iter().map(|(k, v)| (*k, Value::str(v))).collect();
    rupal_form::php::to_str(&rupal_form::php::t(s, &args))
}

/// `Placeholder for the @preview_fallback`: the fallback string is a
/// `TranslatableMarkup` (`"@field" field`), printed as is.
fn placeholder_markup(fallback: &str) -> Value {
    rupal_form::php::t(
        "Placeholder for the @preview_fallback",
        &[(
            "@preview_fallback",
            rupal_render::markup::markup_value(fallback),
        )],
    )
}

/// `"@field" field` (`getPreviewFallbackString()` of field blocks).
fn field_fallback(label: &str) -> String {
    t_str("\"@field\" field", &[("@field", label)])
}

/// The `#theme block` element of `BlockComponentRenderArray::onBuildRender()`.
#[allow(clippy::too_many_arguments)]
fn block_build(
    c: &SectionComponent,
    configuration: PhpArray,
    plugin_id: &str,
    base: &str,
    derivative: Option<String>,
    mut content: PhpArray,
    contextual: bool,
    preview: bool,
) -> PhpArray {
    let mut build = PhpArray::new();
    build.insert("#theme", Value::str("block"));
    build.insert("#configuration", Value::Array(configuration));
    build.insert("#plugin_id", Value::str(plugin_id));
    build.insert("#base_plugin_id", Value::str(base));
    build.insert(
        "#derivative_plugin_id",
        derivative.map_or(Value::Null, |d| Value::str(&d)),
    );
    build.insert("#in_preview", Value::Bool(preview));
    build.insert("#weight", Value::Int(c.weight));
    if let Some(a) = content.remove("#attributes") {
        build.insert("#attributes", a);
    }
    if contextual
        && let Some(Value::Array(links)) = content.get("#contextual_links")
        && !links.is_empty()
    {
        build.insert("#contextual_links", Value::Array(links.clone()));
    }
    // The content's cacheability bubbles from the child.
    build.insert("content", Value::Array(content));
    build
}
