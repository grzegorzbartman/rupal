//! The Layout Builder UI: the section
//! storage of a request (`layout_builder.param_converter` with the
//! tempstore, `LayoutTempstoreRepository::get()`), `PrepareLayout`, the
//! `LayoutBuilder` render element and the "Edit layout" pages of nodes
//! (`OverridesEntityForm`) and of node view displays
//! (`DefaultsEntityForm`), with their Save, Discard changes and Revert
//! buttons and the confirm forms behind them.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi};
use rupal_field::widget::{FormDisplay, FormDisplayComponent, WidgetEnv};
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_module_layout_discovery::Layout;
use rupal_module_node::view::{self as node_view, NodePage};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::Url;

use crate::section::Section;
use crate::storage::{self, FIELD_NAME, StorageKind};
use crate::tempstore::{
    LayoutItem, LayoutTempstore, OverrideEntity, RawValues, StorageRef, new_defaults,
    new_overrides, node_raw_values,
};

pub(crate) fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Logic(e.to_string())
}

pub(crate) fn needs_request() -> PageError {
    PageError::Setup("the layout builder pages need the request".into())
}

/// A PHP array from pairs.
pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// `t()` as a string.
pub(crate) fn t_str(s: &str, args: &[(&str, Value)]) -> String {
    php::to_str(&t(s, args))
}

/// A `#url` value of a route.
pub(crate) fn route_url(route: &str, params: &[(&str, Value)]) -> Value {
    rupal_theme::values::url_value(&Url::from_route(route, arr(params), PhpArray::new()))
}

/// The site's default language.
pub(crate) fn default_langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

/// The section storage of the request: `{section_storage_type}` and
/// `{section_storage}` path parameters (`overrides` + `node.1`,
/// `defaults` + `node.article.default`), or the route defaults of the
/// layout pages with the `node`, `node_type` and `view_mode_name`
/// parameters.
///
/// # Errors
///
/// `NotFound` for an unknown storage or ID; `NotImplemented` for entity
/// types other than nodes.
pub fn storage_ref(ctx: &PageContext) -> Result<StorageRef, PageError> {
    let req = &ctx.request;
    let kind = req
        .raw_parameter("section_storage_type")
        .filter(|s| !s.is_empty())
        .or_else(|| req.route_default("section_storage_type"))
        .ok_or(PageError::NotFound)?
        .to_owned();
    let id = req
        .raw_parameter("section_storage")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let langcode = default_langcode(ctx);
    match kind.as_str() {
        "overrides" => {
            let (entity_type, eid) = match &id {
                Some(id) => {
                    let (t, i) = id.split_once('.').ok_or(PageError::NotFound)?;
                    (t.to_owned(), i.to_owned())
                }
                None => (
                    "node".to_owned(),
                    req.raw_parameter("node")
                        .ok_or(PageError::NotFound)?
                        .to_owned(),
                ),
            };
            if entity_type != "node" {
                return Err(PageError::NotImplemented(format!(
                    "layout builder overrides of {entity_type}"
                )));
            }
            Ok(StorageRef::Overrides {
                entity_type,
                id: eid.parse().map_err(|_| PageError::NotFound)?,
                view_mode: "default".into(),
                langcode,
            })
        }
        "defaults" => {
            let (entity_type, bundle, view_mode) = match &id {
                Some(id) => {
                    let mut parts = id.splitn(3, '.');
                    let (Some(t), Some(b), Some(m)) = (parts.next(), parts.next(), parts.next())
                    else {
                        return Err(PageError::NotFound);
                    };
                    (t.to_owned(), b.to_owned(), m.to_owned())
                }
                None => (
                    "node".to_owned(),
                    req.raw_parameter("node_type")
                        .ok_or(PageError::NotFound)?
                        .to_owned(),
                    req.raw_parameter("view_mode_name")
                        .unwrap_or("default")
                        .to_owned(),
                ),
            };
            if entity_type != "node" {
                return Err(PageError::NotImplemented(format!(
                    "layout builder defaults of {entity_type}"
                )));
            }
            Ok(StorageRef::Defaults {
                entity_type,
                bundle,
                view_mode,
            })
        }
        other => Err(PageError::NotImplemented(format!(
            "section storage {other}"
        ))),
    }
}

/// The section storage of a request, loaded: the tempstore row when there
/// is one, else the stored sections.
#[derive(Clone)]
pub struct SectionStorage {
    /// Which storage.
    pub sref: StorageRef,
    /// The tempstore row (`LayoutTempstoreRepository::has()`).
    pub item: Option<LayoutItem>,
    /// The sections (`getSections()`).
    pub sections: Vec<Section>,
    /// The bundle.
    pub bundle: String,
    /// The view display config of the bundle (`node.<bundle>.<mode>`).
    pub display: PhpArray,
    /// The display's config name.
    pub display_name: String,
    /// The entity of the preview: the node, or the sample entity of a
    /// display (`None`: no sample entity in the tempstore).
    pub page: Option<Arc<NodePage>>,
    /// The overrides entity has sections of its own (`isOverridden()`).
    pub overridden: bool,
    /// The tempstore of the request's user.
    pub store: LayoutTempstore,
}

impl std::fmt::Debug for SectionStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SectionStorage")
            .field("sref", &self.sref)
            .field("sections", &self.sections.len())
            .finish_non_exhaustive()
    }
}

/// The node type's label.
pub(crate) fn bundle_label(ctx: &PageContext, bundle: &str) -> String {
    ctx.config
        .string(&format!("node.type.{bundle}"), &["name"])
        .unwrap_or_else(|| bundle.to_owned())
}

/// A content entity from the raw values of a sample entity in the
/// tempstore (`SampleEntityGenerator::get()`).
async fn sample_page(
    ctx: &PageContext,
    req: &ControllerRequest,
    bundle: &str,
    values: Vec<(String, Value)>,
) -> Result<NodePage, PageError> {
    let t = rupal_entity::entity_type::entity_type("node")
        .ok_or_else(|| PageError::Setup("no node entity type".into()))?;
    let storage = SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?;
    let langcode = default_langcode(ctx);
    let save_ctx = SaveContext {
        time: req.services.time.as_ref(),
        current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
        default_langcode: &langcode,
    };
    let values: Vec<(String, Value)> = values
        .into_iter()
        .filter(|(_, v)| !matches!(v, Value::Array(a) if a.is_empty()))
        .collect();
    let node = storage.create(&values, &save_ctx).await.map_err(setup)?;
    Ok(NodePage {
        node,
        fields: node_view::bundle_fields(&ctx.config, bundle)?,
        users: std::collections::HashMap::new(),
        terms: std::collections::HashMap::new(),
        files: std::collections::HashMap::new(),
        media: std::collections::HashMap::new(),
        nodes: std::collections::HashMap::new(),
        editor_files: std::collections::HashMap::new(),
    })
}

impl SectionStorage {
    /// `layout_builder.param_converter` with
    /// `LayoutTempstoreRepository::get()`.
    ///
    /// # Errors
    ///
    /// `NotFound` for a missing entity or display; database errors.
    pub async fn load(ctx: &PageContext, req: &ControllerRequest) -> Result<Self, PageError> {
        let sref = storage_ref(ctx)?;
        let store = LayoutTempstore::for_request(&req.services, ctx.account.uid);
        let item = store.get(&sref).await.map_err(setup)?;
        match &sref {
            StorageRef::Overrides { id, .. } => {
                let page = node_view::load(&req.services.conn, &ctx.config, *id)
                    .await?
                    .ok_or(PageError::NotFound)?;
                let bundle = page.node.bundle();
                let display_name = format!("core.entity_view_display.node.{bundle}.default");
                let display = ctx
                    .config
                    .get(&display_name)
                    .cloned()
                    .ok_or(PageError::NotFound)?;
                let own = storage::override_sections(&page.node).map_err(setup)?;
                let overridden = !own.is_empty();
                let sections = match &item {
                    Some(i) => i.sections().map_err(setup)?,
                    None if overridden => own,
                    // The copy of the default sections carries
                    // `Section::getLayoutSettings()`: the layout plugin's
                    // configuration (defaults merged first: `label`,
                    // `column_widths`, then `context_mapping`).
                    None => storage::default_sections(&display)
                        .map_err(setup)?
                        .into_iter()
                        .map(|mut s| {
                            s.layout_settings = crate::section_forms::layout_configuration(
                                &s.layout_id,
                                &s.layout_settings,
                            );
                            s
                        })
                        .collect(),
                };
                Ok(Self {
                    sref,
                    item,
                    sections,
                    bundle,
                    display,
                    display_name,
                    page: Some(Arc::new(page)),
                    overridden,
                    store,
                })
            }
            StorageRef::Defaults {
                bundle, view_mode, ..
            } => {
                let display_name = format!("core.entity_view_display.node.{bundle}.{view_mode}");
                let display = ctx
                    .config
                    .get(&display_name)
                    .cloned()
                    .ok_or(PageError::NotFound)?;
                let sections = match &item {
                    Some(i) => i.sections().map_err(setup)?,
                    None => storage::default_sections(&display).map_err(setup)?,
                };
                let page = match store.sample_entity("node", bundle).await.map_err(setup)? {
                    Some(values) => Some(Arc::new(sample_page(ctx, req, bundle, values).await?)),
                    None => None,
                };
                Ok(Self {
                    bundle: bundle.clone(),
                    sref,
                    item,
                    sections,
                    display,
                    display_name,
                    page,
                    overridden: false,
                    store,
                })
            }
        }
    }

    /// The storage type (`overrides`, `defaults`).
    pub fn storage_type(&self) -> &'static str {
        self.sref.storage_type()
    }

    /// The storage ID (`node.1`, `node.article.default`).
    pub fn storage_id(&self) -> String {
        self.sref.storage_id()
    }

    /// `getLayoutBuilderUrl($rel)` route name and parameters.
    pub fn layout_route(&self, rel: &str) -> (String, PhpArray) {
        match &self.sref {
            StorageRef::Overrides { id, .. } => (
                format!("layout_builder.overrides.node.{rel}"),
                arr(&[("node", Value::Int(*id))]),
            ),
            StorageRef::Defaults {
                bundle, view_mode, ..
            } => (
                format!("layout_builder.defaults.node.{rel}"),
                arr(&[
                    ("node_type", Value::str(bundle)),
                    ("view_mode_name", Value::str(view_mode)),
                ]),
            ),
        }
    }

    /// `getRedirectUrl()`: the entity, or the display's Manage display page.
    pub fn redirect_route(&self) -> (String, PhpArray) {
        match &self.sref {
            StorageRef::Overrides { id, .. } => (
                "entity.node.canonical".into(),
                arr(&[("node", Value::Int(*id))]),
            ),
            StorageRef::Defaults {
                bundle, view_mode, ..
            } => (
                "entity.entity_view_display.node.view_mode".into(),
                arr(&[
                    ("node_type", Value::str(bundle)),
                    ("view_mode_name", Value::str(view_mode)),
                ]),
            ),
        }
    }

    /// `label()`: the entity's label, or `@bundle @label` of a display.
    pub fn label(&self, ctx: &PageContext) -> String {
        match &self.sref {
            StorageRef::Overrides { .. } => self
                .page
                .as_ref()
                .map(|p| entity_form::text(&p.node, "title", "value"))
                .unwrap_or_default(),
            StorageRef::Defaults { .. } => t_str(
                "@bundle @label",
                &[
                    ("@bundle", Value::str(&bundle_label(ctx, &self.bundle))),
                    ("@label", Value::str("content items")),
                ],
            ),
        }
    }

    /// `LayoutTempstoreRepository::set()` of these sections: the stored row
    /// with the new sections, or a new row in PHP's format.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub async fn save_tempstore(
        &mut self,
        ctx: &PageContext,
        req: &ControllerRequest,
    ) -> Result<(), PageError> {
        let mut item = match self.item.take() {
            Some(mut i) => {
                i.set_sections(&self.sections).map_err(setup)?;
                i
            }
            None => self.new_item(ctx, req).await?,
        };
        self.store.set(&self.sref, &mut item).await.map_err(setup)?;
        self.item = Some(item);
        Ok(())
    }

    /// A new tempstore row of the storage (`serialize()` of the section
    /// storage plugin with its contexts).
    async fn new_item(
        &self,
        ctx: &PageContext,
        req: &ControllerRequest,
    ) -> Result<LayoutItem, PageError> {
        let storage = match &self.sref {
            StorageRef::Overrides { id, .. } => {
                let fields = node_view::bundle_fields(&ctx.config, &self.bundle)?;
                let mut dedicated: Vec<(String, Vec<String>)> = fields
                    .iter()
                    .filter(|f| !f.storage.base_field && !f.storage.custom_storage)
                    .map(|f| {
                        let columns = f
                            .storage
                            .schema
                            .as_ref()
                            .and_then(|s| match s.get("columns") {
                                Some(Value::Array(c)) => {
                                    Some(c.iter().map(|(k, _)| php::key_str(k)).collect::<Vec<_>>())
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                        (f.name.clone(), columns)
                    })
                    .collect();
                dedicated.sort_by(|a, b| a.0.cmp(&b.0));
                let values: RawValues = node_raw_values(&req.services.conn, *id, &dedicated)
                    .await
                    .map_err(setup)?;
                new_overrides(
                    &OverrideEntity {
                        values,
                        menu_ui: ctx.module_exists("menu_ui"),
                    },
                    self.sref.view_mode(),
                    &self.sections,
                )
            }
            StorageRef::Defaults {
                bundle, view_mode, ..
            } => {
                // The display entity as loaded (`EntityDisplayBase::init()`
                // adds the components of the base fields that are not
                // display-configurable: `uid`, `title`, `created`).
                let conn = &req.services.conn;
                let fields = rupal_module_node::node_type::bundle_config_fields(conn, bundle)
                    .await
                    .map_err(setup)?;
                let langcode = self
                    .display
                    .get("langcode")
                    .map(php::to_str)
                    .unwrap_or_else(|| "en".into());
                let spec = rupal_module_node::node_type::display_spec(
                    rupal_field::crud::DisplayContext::View,
                    bundle,
                    view_mode,
                    fields,
                    &langcode,
                );
                let loaded = rupal_field::crud::EntityDisplay::load(conn, spec)
                    .await
                    .map_err(setup)?;
                let mut values = self.display.clone();
                // The stored components first, then those of init() in the
                // order of Node::baseFieldDefinitions() (the owner field
                // comes before `title`).
                const ORDER: &[&str] = &["uid", "title", "status", "created", "changed"];
                let stored = php::arr(&self.display, "content");
                let mut content = PhpArray::new();
                for (k, v) in loaded.content().iter() {
                    if stored.get(k.clone()).is_some() {
                        content.insert(k.clone(), v.clone());
                    }
                }
                let mut added: Vec<(ArrayKey, Value)> = loaded
                    .content()
                    .iter()
                    .filter(|(k, _)| stored.get((*k).clone()).is_none())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                added.sort_by_key(|(k, _)| {
                    let k = php::key_str(k);
                    ORDER.iter().position(|o| *o == k).unwrap_or(ORDER.len())
                });
                for (k, v) in added {
                    content.insert(k, v);
                }
                values.insert("content", Value::Array(content));
                // init() hides the fields whose view display options are
                // `region: hidden` and not configurable: the node's
                // `langcode` and the layout field.
                let mut hidden = loaded.hidden().clone();
                let has_layout_field = node_view::bundle_fields(&ctx.config, bundle)?
                    .iter()
                    .any(|f| f.name == FIELD_NAME);
                for name in ["langcode", FIELD_NAME] {
                    if (name == "langcode" || has_layout_field)
                        && hidden.get(name).is_none()
                        && loaded.content().get(name).is_none()
                    {
                        hidden.insert(name, Value::Bool(true));
                    }
                }
                values.insert("hidden", Value::Array(hidden));
                new_defaults(&values, &self.sections)
            }
        };
        Ok(LayoutItem {
            owner: Value::str(&ctx.account.uid.to_string()),
            updated: req.services.time.request_time(),
            storage,
        })
    }

    /// `LayoutTempstoreRepository::delete()`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub async fn delete_tempstore(&self) -> Result<(), PageError> {
        self.store.delete(&self.sref).await.map_err(setup)
    }

    /// `PrepareLayout::onPrepareLayout()`: a warning for pending changes,
    /// else the storage goes to the tempstore (an override that is not
    /// overridden yet gets the default sections first).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub async fn prepare(
        &mut self,
        ctx: &PageContext,
        req: &ControllerRequest,
    ) -> Result<(), PageError> {
        if self.item.is_some() {
            let messenger = rupal_form::SessionMessenger(Arc::clone(&req.services.session));
            rupal_form::Messenger::add_message(
                &messenger,
                t("You have unsaved changes.", &[]),
                "warning",
            );
            return Ok(());
        }
        self.save_tempstore(ctx, req).await
    }

    /// `getSection($delta)` with PHP's error for a missing delta.
    ///
    /// # Errors
    ///
    /// `NotFound` (`OutOfBoundsException`).
    pub fn section(&self, delta: usize) -> Result<&Section, PageError> {
        self.sections.get(delta).ok_or(PageError::NotFound)
    }
}

// The LayoutBuilder element ------------------------------------------------

fn link(title: Value, url: Value, classes: &[&str]) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", title),
        ("#url", url),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(classes)),
                ("data-dialog-type", Value::str("dialog")),
                ("data-dialog-renderer", Value::str("off_canvas")),
            ])),
        ),
    ]))
}

const ADD_LINK: &[&str] = &[
    "use-ajax",
    "layout-builder__link",
    "layout-builder__link--add",
];

/// The section label (`Section @section` without a `label` setting).
pub(crate) fn section_label(section: &Section, delta: usize) -> String {
    let label = section
        .layout_settings
        .get("label")
        .map(php::to_str)
        .unwrap_or_default();
    if label.is_empty() {
        t_str(
            "Section @section",
            &[("@section", Value::Int(delta_int(delta) + 1))],
        )
    } else {
        label
    }
}

pub(crate) fn delta_int(delta: usize) -> i64 {
    i64::try_from(delta).unwrap_or(i64::MAX)
}

fn add_section_link(st: &SectionStorage, delta: usize) -> Value {
    let count = st.sections.len();
    let title = if delta == count {
        if delta == 0 {
            t("Add section", &[])
        } else {
            t(
                "Add section <span class=\"visually-hidden\">at end of layout</span>",
                &[],
            )
        }
    } else if delta == 0 {
        t(
            "Add section <span class=\"visually-hidden\">at start of layout</span>",
            &[],
        )
    } else {
        t(
            "Add section <span class=\"visually-hidden\">between @first and @second</span>",
            &[
                ("@first", Value::Int(delta_int(delta))),
                ("@second", Value::Int(delta_int(delta) + 1)),
            ],
        )
    };
    let url = route_url(
        "layout_builder.choose_section",
        &[
            ("section_storage_type", Value::str(st.storage_type())),
            ("section_storage", Value::str(&st.storage_id())),
            ("delta", Value::Int(delta_int(delta))),
        ],
    );
    Value::Array(arr(&[
        ("link", link(title, url, ADD_LINK)),
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&["layout-builder__add-section"])),
                (
                    "data-layout-builder-highlight-id",
                    Value::str(&format!("section-{delta}")),
                ),
            ])),
        ),
    ]))
}

fn administrative_section(
    ctx: &PageContext,
    st: &SectionStorage,
    delta: usize,
    mut build: PhpArray,
) -> Result<Value, PageError> {
    let section = st.section(delta)?;
    let storage_type = st.storage_type();
    let storage_id = st.storage_id();
    let label = section_label(section, delta);
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("no request context".into()))?;
    let definition = snapshot
        .plugins::<Layout>()
        .get_definition(&section.layout_id)?;
    let d = delta_int(delta);
    for (region, region_label) in definition.definition.regions {
        let region_label = t_str(region_label, &[]);
        if !matches!(build.get(*region), Some(Value::Array(_))) {
            build.insert(*region, Value::Array(PhpArray::new()));
        }
        let Some(Value::Array(r)) = build.get_mut(*region) else {
            continue;
        };
        for key in php::children(r, false) {
            let uuid = php::key_str(&key);
            let Some(Value::Array(block)) = r.get_mut(key) else {
                continue;
            };
            let attributes = php::arr_mut(block, "#attributes");
            php::push(attributes, "class", Value::str("js-layout-builder-block"));
            php::push(attributes, "class", Value::str("layout-builder-block"));
            attributes.insert("data-layout-block-uuid", Value::str(&uuid));
            attributes.insert("data-layout-builder-highlight-id", Value::str(&uuid));
            block.insert(
                "#contextual_links",
                Value::Array(arr(&[(
                    "layout_builder_block",
                    Value::Array(arr(&[
                        (
                            "route_parameters",
                            Value::Array(arr(&[
                                ("section_storage_type", Value::str(storage_type)),
                                ("section_storage", Value::str(&storage_id)),
                                ("delta", Value::Int(d)),
                                ("region", Value::str(region)),
                                ("uuid", Value::str(&uuid)),
                            ])),
                        ),
                        (
                            "metadata",
                            Value::Array(arr(&[("operations", Value::str("move:update:remove"))])),
                        ),
                    ])),
                )])),
            );
        }
        let add_url = route_url(
            "layout_builder.choose_block",
            &[
                ("section_storage_type", Value::str(storage_type)),
                ("section_storage", Value::str(&storage_id)),
                ("delta", Value::Int(d)),
                ("region", Value::str(region)),
            ],
        );
        let add_title = t(
            "Add block <span class=\"visually-hidden\">in @section, @region region</span>",
            &[
                ("@section", Value::str(&label)),
                ("@region", Value::str(&region_label)),
            ],
        );
        r.insert(
            "layout_builder_add_block",
            Value::Array(arr(&[
                ("link", link(add_title, add_url, ADD_LINK)),
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["layout-builder__add-block"])),
                        (
                            "data-layout-builder-highlight-id",
                            Value::str(&format!("block-{delta}-{region}")),
                        ),
                    ])),
                ),
                ("#weight", Value::Int(1000)),
            ])),
        );
        let attributes = php::arr_mut(r, "#attributes");
        attributes.insert("data-region", Value::str(region));
        php::push(attributes, "class", Value::str("layout-builder__region"));
        php::push(attributes, "class", Value::str("js-layout-builder-region"));
        attributes.insert("role", Value::str("group"));
        attributes.insert(
            "aria-label",
            t(
                "@region region in @section",
                &[
                    ("@region", Value::str(&region_label)),
                    ("@section", Value::str(&label)),
                ],
            ),
        );
        // `min()` of the weights of every value of the region (0 for the
        // properties and children without one).
        let min = r
            .iter()
            .map(|(_, v)| match v {
                Value::Array(a) => a.get("#weight").map_or(0, rupal_typed_data::php::to_int),
                _ => 0,
            })
            .min()
            .unwrap_or(0);
        r.insert(
            "region_label",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        (
                            "class",
                            list(&["layout__region-info", "layout-builder__region-label"]),
                        ),
                        ("aria-hidden", Value::Bool(true)),
                    ])),
                ),
                (
                    "#markup",
                    t("Region: @region", &[("@region", Value::str(&region_label))]),
                ),
                ("#weight", Value::Int(min - 1)),
            ])),
        );
    }
    let attributes = php::arr_mut(&mut build, "#attributes");
    attributes.insert(
        "data-layout-update-url",
        Value::str(&format!(
            "{}/layout_builder/move/block/{storage_type}/{storage_id}",
            base_path(ctx)
        )),
    );
    attributes.insert("data-layout-delta", Value::Int(d));
    php::push(attributes, "class", Value::str("layout-builder__layout"));
    attributes.insert(
        "data-layout-builder-highlight-id",
        Value::str(&format!("section-update-{delta}")),
    );
    let section_params = [
        ("section_storage_type", Value::str(storage_type)),
        ("section_storage", Value::str(&storage_id)),
        ("delta", Value::Int(d)),
    ];
    Ok(Value::Array(arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&["layout-builder__section"])),
                ("role", Value::str("group")),
                ("aria-label", Value::str(&label)),
            ])),
        ),
        (
            "remove",
            link(
                t("Remove @section", &[("@section", Value::str(&label))]),
                route_url("layout_builder.remove_section", &section_params),
                &[
                    "use-ajax",
                    "layout-builder__link",
                    "layout-builder__link--remove",
                ],
            ),
        ),
        (
            "section_label",
            Value::Array(arr(&[
                (
                    "#markup",
                    t(
                        "<span class=\"layout-builder__section-label\" aria-hidden=\"true\">@section</span>",
                        &[("@section", Value::str(&label))],
                    ),
                ),
                // Every ported layout is a `PluginFormInterface`.
                ("#access", Value::Bool(false)),
            ])),
        ),
        ("configure", {
            let mut l = link(
                t("Configure @section", &[("@section", Value::str(&label))]),
                route_url("layout_builder.configure_section", &section_params),
                &[
                    "use-ajax",
                    "layout-builder__link",
                    "layout-builder__link--configure",
                ],
            );
            if let Value::Array(a) = &mut l {
                a.insert("#access", Value::Bool(true));
            }
            l
        }),
        ("layout-builder__section", Value::Array(build)),
    ])))
}

/// The base path of the site (`''` at the docroot).
fn base_path(_ctx: &PageContext) -> String {
    String::new()
}

/// `LayoutBuilder::layout()`: the add section links, the administrative
/// sections (preview builds), the library, `currentPathIsAdmin`, the
/// container and `max-age` 0.
///
/// # Errors
///
/// `NotImplemented` without a preview entity; render errors.
pub async fn layout_element(
    ctx: &PageContext,
    req: &ControllerRequest,
    st: &SectionStorage,
) -> Result<PhpArray, PageError> {
    let page = st.page.as_deref().ok_or_else(|| {
        PageError::NotImplemented("layout builder sample entity generation".into())
    })?;
    let previews = crate::render::preview_sections(
        ctx,
        &req.services.conn,
        page,
        &st.sections,
        st.sref.view_mode(),
    )
    .await?;
    let mut output = PhpArray::new();
    for (delta, build) in previews.into_iter().enumerate() {
        output.push(add_section_link(st, delta));
        output.push(administrative_section(ctx, st, delta, build)?);
    }
    output.push(add_section_link(st, st.sections.len()));
    output.insert(
        "#attached",
        Value::Array(arr(&[
            ("library", list(&["layout_builder/drupal.layout_builder"])),
            (
                "drupalSettings",
                Value::Array(arr(&[(
                    "path",
                    Value::Array(arr(&[("currentPathIsAdmin", Value::Bool(true))])),
                )])),
            ),
        ])),
    );
    output.insert("#type", Value::str("container"));
    output.insert(
        "#attributes",
        Value::Array(arr(&[
            ("id", Value::str("layout-builder")),
            (
                "class",
                list(&[
                    "layout-builder",
                    &format!("layout-builder--{}", st.storage_type()),
                ]),
            ),
        ])),
    );
    output.insert("#cache", Value::Array(arr(&[("max-age", Value::Int(0))])));
    Ok(output)
}

// The layout pages -----------------------------------------------------------

/// `LayoutBuilderEntityFormTrait::buildMessageContainer()`.
fn message_container(message: Value, kind: &str) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[(
                "class",
                list(&[
                    "layout-builder__message",
                    &format!("layout-builder__message--{kind}"),
                ]),
            )])),
        ),
        (
            "message",
            Value::Array(arr(&[
                ("#theme", Value::str("status_messages")),
                (
                    "#message_list",
                    Value::Array(arr(&[(
                        "status",
                        Value::Array({
                            let mut a = PhpArray::new();
                            a.push(message);
                            a
                        }),
                    )])),
                ),
                (
                    "#status_headings",
                    Value::Array(arr(&[("status", t("Status message", &[]))])),
                ),
            ])),
        ),
        ("#weight", Value::Int(-900)),
    ]))
}

/// `buildActions()` of the layout forms: the role and label, "Save
/// layout", "Discard changes", the content preview toggle.
fn layout_actions(mut actions: PhpArray, uid: u64) -> PhpArray {
    let attributes = php::arr_mut(&mut actions, "#attributes");
    attributes.insert("role", Value::str("region"));
    attributes.insert("aria-label", t("Layout Builder tools", &[]));
    if let Some(Value::Array(s)) = actions.get_mut("submit") {
        s.insert("#value", t("Save layout", &[]));
    }
    actions.insert("#weight", Value::Int(-1000));
    actions.insert(
        "discard_changes",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#value", t("Discard changes", &[])),
            ("#submit", list(&["::redirectOnSubmit"])),
            ("#redirect", Value::str("discard_changes")),
        ])),
    );
    actions.insert(
        "preview_toggle",
        Value::Array(arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["js-show"]))])),
            ),
            (
                "toggle_content_preview",
                Value::Array(arr(&[
                    ("#title", t("Show content preview", &[])),
                    ("#type", Value::str("checkbox")),
                    ("#value", Value::Bool(true)),
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "data-content-preview-id",
                            Value::str(&format!("Drupal.layout_builder.content_preview.{uid}")),
                        )])),
                    ),
                    ("#id", Value::str("layout-builder-content-preview")),
                ])),
            ),
        ])),
    );
    actions
}

/// `redirectOnSubmit()`: the layout route of the button's `#redirect`.
fn redirect_on_submit(st: &SectionStorage, state: &mut FormState) {
    let rel = state
        .triggering_element
        .as_ref()
        .map(|e| php::str_of(e, "#redirect"))
        .unwrap_or_default();
    let (route, params) = st.layout_route(&rel);
    state.set_redirect(&route, params);
}

/// `OverridesEntityForm` (`entity_form.node.layout_builder`).
#[derive(Clone)]
pub struct OverridesForm {
    st: SectionStorage,
    base: ContentEntityForm,
    new_revision_default: bool,
    defaults_link: Option<String>,
    bundle_label: String,
    uid: u64,
    req: Arc<ControllerRequest>,
}

impl std::fmt::Debug for OverridesForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverridesForm").finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for OverridesForm {
    fn form_id(&self) -> String {
        format!("node_{}_layout_builder_form", self.st.bundle)
    }

    fn base_form_id(&self) -> Option<String> {
        Some("node_layout_builder_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut form = self.base.form(
            form,
            RevisionUi::Shown {
                new_revision_default: self.new_revision_default,
            },
            &[FIELD_NAME],
        )?;
        // EntityForm::buildForm(): the entity's cache tag.
        if let Some(id) = self.base.entity.id() {
            entity_form::add_cache_dependency(&mut form, &format!("node:{id}"), true);
        }
        // The widget wrapper of the layout field; the LayoutBuilder element
        // itself renders after the form.
        set(
            &mut form,
            FIELD_NAME,
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                ("#parents", list(&[format!("{FIELD_NAME}_wrapper")])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&[
                            "field--type-layout-section",
                            "field--name-layout-builder__layout",
                            "field--widget-layout-builder-widget",
                        ]),
                    )])),
                ),
                ("#weight", Value::Int(-10)),
                ("#access", Value::Bool(true)),
            ])),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("layout-builder-form"),
        );
        let message = match &self.defaults_link {
            Some(href) => t(
                "You are editing the layout for this @bundle @singular_label. <a href=\":link\">Edit the template for all @bundle @plural_label instead.</a>",
                &[
                    ("@bundle", Value::str(&self.bundle_label)),
                    ("@singular_label", Value::str("content item")),
                    ("@plural_label", Value::str("content items")),
                    (":link", Value::str(href)),
                ],
            ),
            None => t(
                "You are editing the layout for this @bundle @singular_label.",
                &[
                    ("@bundle", Value::str(&self.bundle_label)),
                    ("@singular_label", Value::str("content item")),
                ],
            ),
        };
        set(
            &mut form,
            "layout_builder_message",
            message_container(message, "overrides"),
        );
        // ContentEntityForm::actions() + buildActions().
        let mut actions = PhpArray::new();
        actions.insert("submit", entity_form::submit_button());
        let mut actions = layout_actions(actions, self.uid);
        if let Some(Value::Array(d)) = actions.get_mut("discard_changes") {
            d.insert("#limit_validation_errors", Value::Array(PhpArray::new()));
        }
        actions.insert(
            "revert",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Revert to defaults", &[])),
                ("#submit", list(&["::redirectOnSubmit"])),
                ("#redirect", Value::str("revert")),
            ])),
        );
        set(
            &mut form,
            "actions",
            Value::Array(entity_form::actions_element(actions)),
        );
        let title = t(
            "Edit layout for %label",
            &[("%label", Value::str(&self.st.label_text()))],
        );
        set(&mut form, "#title", title);
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            "redirectOnSubmit" => {
                redirect_on_submit(&self.st, state);
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl SectionStorage {
    fn label_text(&self) -> String {
        match &self.sref {
            StorageRef::Overrides { .. } => self
                .page
                .as_ref()
                .map(|p| entity_form::text(&p.node, "title", "value"))
                .unwrap_or_default(),
            StorageRef::Defaults { .. } => String::new(),
        }
    }
}

/// The serialized `layout_builder__layout` items of sections.
pub(crate) fn section_items(sections: &[Section]) -> Vec<rupal_entity::sql::Item> {
    sections
        .iter()
        .map(|s| vec![("section".to_owned(), DbValue::Bytes(s.serialize()))])
        .collect()
}

impl OverridesForm {
    /// `OverridesEntityForm::save()`: the entity with the tempstore's
    /// sections (`LayoutBuilderWidget::extractFormValues()`), saved; the
    /// tempstore row deleted, the message, the redirect to the entity.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut node = self.base.copy_form_values(state);
        self.base.set_new_revision(&mut node, state);
        node.set(FIELD_NAME, section_items(&self.st.sections));
        self.base.update_changed_time(&mut node);
        let nid = self.base.save(&mut node).await?;
        entity_form::invalidate_tags(
            &self.base.services,
            &[format!("node:{nid}"), "node_list".to_owned()],
        )
        .await;
        self.st.delete_tempstore().await.map_err(form_err)?;
        ctx.messenger
            .add_message(t("The layout override has been saved.", &[]), "status");
        let (route, params) = self.st.redirect_route();
        state.set_redirect(&route, params);
        let _ = &self.req;
        Ok(())
    }
}

/// The node's `revision_log` form component (`getDisplayOptions('form')`
/// of the base field).
fn revision_log_component() -> FormDisplayComponent {
    FormDisplayComponent {
        name: "revision_log".into(),
        widget: "string_textarea".into(),
        settings: arr(&[("rows", Value::Int(4)), ("placeholder", Value::str(""))]),
        third_party_settings: PhpArray::new(),
        weight: Value::Int(25),
    }
}

async fn overrides_form(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    st: SectionStorage,
) -> Result<OverridesForm, PageError> {
    let page = st.page.clone().ok_or(PageError::NotFound)?;
    let node = page.node.clone();
    let bundle = st.bundle.clone();
    let display = FormDisplay {
        id: format!("node.{bundle}.layout_builder"),
        stored: false,
        components: vec![
            FormDisplayComponent {
                name: FIELD_NAME.into(),
                widget: "layout_builder_widget".into(),
                settings: PhpArray::new(),
                third_party_settings: PhpArray::new(),
                weight: Value::Int(-10),
            },
            revision_log_component(),
        ],
    };
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let nid = node.id();
    let env = WidgetEnv {
        entity_bundle: bundle.clone(),
        entity_langcode: node.langcode(),
        ckeditor5: ctx.module_exists("ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: true,
        text_formats: entity_form::text_formats(ctx),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates: Vec::new(),
        entity_is_new: false,
        entity_type: "node".into(),
        entity_id: nid,
        internal_path: nid.map(|n| format!("node/{n}")),
        labels: Vec::new(),
        timezone,
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: true,
        comment_counts: Vec::new(),
        ..WidgetEnv::default()
    };
    let edit_denied =
        entity_form::edit_denied_fields(&req.services.conn, &ctx.account, &node, &display).await?;
    let new_revision_default = ctx
        .config
        .value(&format!("node.type.{bundle}"), &["new_revision"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let defaults_link = (ctx.account.has_permission("configure any layout")
        && ctx.account.has_permission("administer node display"))
    .then(|| format!("/admin/structure/types/manage/{bundle}/display/default/layout"));
    Ok(OverridesForm {
        base: ContentEntityForm {
            entity: node,
            fields: page.fields.clone(),
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode: default_langcode(ctx),
        },
        new_revision_default,
        defaults_link,
        bundle_label: bundle_label(ctx, &bundle),
        uid: ctx.account.uid,
        req: Arc::clone(req),
        st,
    })
}

/// `DefaultsEntityForm` (`entity_form.entity_view_display.layout_builder`).
#[derive(Debug, Clone)]
pub struct DefaultsForm {
    st: SectionStorage,
    label: String,
    bundle_label: String,
    uid: u64,
    services: rupal_page::RequestServices,
}

#[async_trait]
impl FormInterface for DefaultsForm {
    fn form_id(&self) -> String {
        "entity_view_display_layout_builder_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("entity_view_display_layout_builder_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("layout-builder-form"),
        );
        set(
            &mut form,
            "layout_builder_message",
            message_container(
                t(
                    "You are editing the layout template for all @bundle @plural_label.",
                    &[
                        ("@bundle", Value::str(&self.bundle_label)),
                        ("@plural_label", Value::str("content items")),
                    ],
                ),
                "defaults",
            ),
        );
        let mut actions = PhpArray::new();
        actions.insert("submit", entity_form::submit_button());
        let actions = layout_actions(actions, self.uid);
        set(
            &mut form,
            "actions",
            Value::Array(entity_form::actions_element(actions)),
        );
        set(
            &mut form,
            "#title",
            t(
                "Edit layout for %label",
                &[("%label", Value::str(&self.label))],
            ),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => {
                crate::display::save_sections(&self.services, &self.st)
                    .await
                    .map_err(form_err)?;
                self.st.delete_tempstore().await.map_err(form_err)?;
                ctx.messenger
                    .add_message(t("The layout has been saved.", &[]), "status");
                let (route, params) = self.st.redirect_route();
                state.set_redirect(&route, params);
                Ok(())
            }
            "redirectOnSubmit" => {
                redirect_on_submit(&self.st, state);
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// A layout page: the form (with PrepareLayout on a GET) and the
/// LayoutBuilder element after it.
async fn layout_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    kind: StorageKind,
) -> Result<ControllerResponse, PageError> {
    let mut st = SectionStorage::load(ctx, req).await?;
    if st.sref.kind() != kind {
        return Err(PageError::NotFound);
    }
    if req.method == "GET" {
        st.prepare(ctx, req).await?;
    }
    let fctx = rupal_page::form::form_context(ctx, req);
    let response = match kind {
        StorageKind::Overrides => {
            let form = overrides_form(ctx, req, st.clone()).await?;
            rupal_page::form::run_form(&form, fctx).await?
        }
        StorageKind::Defaults => {
            let form = DefaultsForm {
                label: st.label(ctx),
                bundle_label: bundle_label(ctx, &st.bundle),
                uid: ctx.account.uid,
                services: req.services.clone(),
                st: st.clone(),
            };
            rupal_page::form::run_form(&form, fctx).await?
        }
    };
    let ControllerResponse::Page(main) = response else {
        return Ok(response);
    };
    let element = layout_element(ctx, req, &st).await?;
    let mut build = PhpArray::new();
    build.insert("form", Value::Array(main.element.to_php()));
    build.insert("layout_builder", Value::Array(element));
    let mut parameters = main.parameters;
    push_node_parameter(ctx, &st, &mut parameters);
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: main.title,
        parameters,
    })))
}

/// The upcast `{node}` of the overrides routes (`/node/{node}/layout`,
/// `.../discard-changes`, `.../revert`): the body class of the node type,
/// the navigation top bar and default_admin's breadcrumb of the entity.
fn push_node_parameter(
    ctx: &PageContext,
    st: &SectionStorage,
    parameters: &mut Vec<(String, Value)>,
) {
    if st.sref.kind() == StorageKind::Overrides
        && let Some(page) = &st.page
        && !parameters.iter().any(|(k, _)| k == "node")
    {
        parameters.push((
            "node".into(),
            rupal_module_node::view::node_object(ctx, page),
        ));
    }
}

/// `entity_form.node.layout_builder` (`layout_builder.overrides.node.view`).
#[plugin(Controller, id = "entity_form.node.layout_builder", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node.layout_builder"),
})]
#[derive(Debug)]
pub struct OverridesController;

impl CreatePlugin<Controller> for OverridesController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for OverridesController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { layout_page(ctx, request, StorageKind::Overrides).await })
    }
}

/// `entity_form.entity_view_display.layout_builder`
/// (`layout_builder.defaults.node.view`).
#[plugin(Controller, id = "entity_form.entity_view_display.layout_builder", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.entity_view_display.layout_builder"),
})]
#[derive(Debug)]
pub struct DefaultsController;

impl CreatePlugin<Controller> for DefaultsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DefaultsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { layout_page(ctx, request, StorageKind::Defaults).await })
    }
}

// Confirm forms --------------------------------------------------------------

/// `ConfirmFormBase::buildForm()` (not an entity form): `#title`, the
/// `confirmation` class, the description, `confirm`, the actions.
pub(crate) fn confirm_form(
    mut form: PhpArray,
    title: Value,
    description: Value,
    confirm: Value,
    cancel: &Url,
) -> PhpArray {
    set(&mut form, "#title", title);
    php::push(
        php::arr_mut(&mut form, "#attributes"),
        "class",
        Value::str("confirmation"),
    );
    set(
        &mut form,
        "description",
        Value::Array(arr(&[("#markup", description)])),
    );
    set(
        &mut form,
        "confirm",
        Value::Array(arr(&[
            ("#type", Value::str("hidden")),
            ("#value", Value::Int(1)),
        ])),
    );
    let mut actions = PhpArray::new();
    actions.insert("#type", Value::str("actions"));
    actions.insert(
        "submit",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#value", confirm),
            ("#button_type", Value::str("primary")),
        ])),
    );
    actions.insert(
        "cancel",
        Value::Array(arr(&[
            ("#type", Value::str("link")),
            ("#title", t("Cancel", &[])),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
            ),
            ("#url", rupal_theme::values::url_value(cancel)),
            (
                "#cache",
                Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
            ),
        ])),
    );
    set(&mut form, "actions", Value::Array(actions));
    if !php::isset(&form, "#theme") {
        set(&mut form, "#theme", Value::str("confirm_form"));
    }
    form
}

/// `drupalSettings.path.currentPathIsAdmin` of the confirm forms.
pub(crate) fn current_path_is_admin(form: &mut PhpArray) {
    let attached = php::arr_mut(form, "#attached");
    let settings = php::arr_mut(attached, "drupalSettings");
    let path = php::arr_mut(settings, "path");
    path.insert("currentPathIsAdmin", Value::Bool(true));
}

/// `DiscardLayoutChangesForm` and `RevertOverridesForm`.
#[derive(Debug, Clone)]
pub struct LayoutConfirmForm {
    st: SectionStorage,
    revert: bool,
    label: String,
    services: rupal_page::RequestServices,
}

#[async_trait]
impl FormInterface for LayoutConfirmForm {
    fn form_id(&self) -> String {
        if self.revert {
            "layout_builder_revert_overrides".into()
        } else {
            "layout_builder_discard_changes".into()
        }
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        current_path_is_admin(&mut form);
        let (route, params) = self.st.layout_route("view");
        let cancel = Url::from_route(&route, params, PhpArray::new());
        let has_entity = self.st.page.is_some();
        let label = Value::str(&self.label);
        let (title, description, confirm) = if self.revert {
            (
                t("Revert to the default layout", &[]),
                if has_entity {
                    t(
                        "The layout for %label will be reverted to its default state. All layout modifications and inline blocks will be reset.",
                        &[("%label", label)],
                    )
                } else {
                    t(
                        "The layout will be reverted to its default state. All layout modifications and inline blocks will be reset.",
                        &[],
                    )
                },
                t("Revert", &[]),
            )
        } else {
            (
                t("Discard unsaved changes", &[]),
                if matches!(self.st.sref, StorageRef::Overrides { .. }) {
                    t(
                        "Any unsaved changes to the layout for %label will be discarded. This action cannot be undone.",
                        &[("%label", label)],
                    )
                } else {
                    t(
                        "Any unsaved changes to the layout will be discarded. This action cannot be undone.",
                        &[],
                    )
                },
                t("Confirm", &[]),
            )
        };
        Ok(confirm_form(form, title, description, confirm, &cancel))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if self.revert {
            // removeAllSections()->save(): the entity without sections.
            if let StorageRef::Overrides { id, .. } = &self.st.sref {
                crate::display::revert_override(&self.services, *id)
                    .await
                    .map_err(form_err)?;
            }
            self.st.delete_tempstore().await.map_err(form_err)?;
            ctx.messenger.add_message(
                t("The layout has been reverted back to defaults.", &[]),
                "status",
            );
        } else {
            self.st.delete_tempstore().await.map_err(form_err)?;
            ctx.messenger.add_message(
                t("The changes to the layout have been discarded.", &[]),
                "status",
            );
        }
        let (route, params) = self.st.redirect_route();
        state.set_redirect(&route, params);
        Ok(())
    }
}

async fn confirm_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    revert: bool,
) -> Result<ControllerResponse, PageError> {
    let st = SectionStorage::load(ctx, req).await?;
    if revert && st.sref.kind() != StorageKind::Overrides {
        return Err(PageError::NotFound);
    }
    let form = LayoutConfirmForm {
        label: st.label_text(),
        st: st.clone(),
        revert,
        services: req.services.clone(),
    };
    let mut response =
        rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await?;
    if let ControllerResponse::Page(main) = &mut response {
        push_node_parameter(ctx, &st, &mut main.parameters);
    }
    Ok(response)
}

/// `DiscardLayoutChangesForm` (`layout_builder.*.discard_changes`).
#[plugin(Controller, id = "Drupal\\layout_builder\\Form\\DiscardLayoutChangesForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\layout_builder\\Form\\DiscardLayoutChangesForm"),
})]
#[derive(Debug)]
pub struct DiscardChangesController;

impl CreatePlugin<Controller> for DiscardChangesController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DiscardChangesController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { confirm_page(ctx, request, false).await })
    }
}

/// `RevertOverridesForm` (`layout_builder.overrides.*.revert`).
#[plugin(Controller, id = "Drupal\\layout_builder\\Form\\RevertOverridesForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\layout_builder\\Form\\RevertOverridesForm"),
})]
#[derive(Debug)]
pub struct RevertController;

impl CreatePlugin<Controller> for RevertController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for RevertController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { confirm_page(ctx, request, true).await })
    }
}
