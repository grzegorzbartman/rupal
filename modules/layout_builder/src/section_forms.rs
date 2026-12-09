//! The forms and controllers of sections and blocks, without JavaScript: `ChooseSectionController`,
//! `ConfigureSectionForm` (add and update), `RemoveSectionForm`,
//! `ChooseBlockController`, `AddBlockForm` and `UpdateBlockForm` (plugin
//! blocks without a `blockForm()` of their own), `RemoveBlockForm` and
//! `MoveBlockForm`. Each change goes to the tempstore
//! ([`SectionStorage::save_tempstore`]).
//!
//! Not ported (501): the off-canvas dialogs (`_wrapper_format`), the
//! drag-and-drop `MoveBlockController`, `AddSectionController`, inline
//! blocks, and the configuration forms of field blocks and of blocks with
//! settings of their own.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_module_layout_discovery::Layout;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::Url;

use crate::section::{Section, SectionComponent};
use crate::ui::{
    SectionStorage, arr, confirm_form, current_path_is_admin, delta_int, form_err, needs_request,
    route_url, setup, t_str,
};

// Request helpers -------------------------------------------------------------

/// The off-canvas variants of the forms and controllers (`isAjax()`).
fn is_ajax(req: &ControllerRequest) -> bool {
    req.query.get("_wrapper_format").is_some() || req.post.get("_drupal_ajax").is_some()
}

/// The section storage of the request, for the no-JS pages only.
async fn load(ctx: &PageContext, req: &ControllerRequest) -> Result<SectionStorage, PageError> {
    if is_ajax(req) {
        return Err(PageError::NotImplemented(
            "layout builder off-canvas dialogs (_wrapper_format)".into(),
        ));
    }
    SectionStorage::load(ctx, req).await
}

/// The `{delta}` path parameter (an integer; `delta` routes have no default).
fn delta_param(ctx: &PageContext) -> Result<usize, PageError> {
    ctx.request
        .raw_parameter("delta")
        .and_then(|d| d.parse().ok())
        .ok_or(PageError::NotFound)
}

/// A string path parameter.
fn text_param(ctx: &PageContext, name: &str) -> Option<String> {
    ctx.request
        .raw_parameter(name)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The parameters of a `layout_builder.*` route of the storage plus more.
fn storage_url(route: &str, st: &SectionStorage, more: &[(&str, Value)]) -> Value {
    let mut params = vec![
        ("section_storage_type", Value::str(st.storage_type())),
        ("section_storage", Value::str(&st.storage_id())),
    ];
    params.extend(more.iter().cloned());
    route_url(route, &params)
}

/// `getLayoutBuilderUrl()`.
fn layout_url(st: &SectionStorage) -> Url {
    let (route, params) = st.layout_route("view");
    Url::from_route(&route, params, PhpArray::new())
}

/// Redirects a form to `getLayoutBuilderUrl()`.
fn redirect_to_layout(st: &SectionStorage, state: &mut FormState) {
    let (route, params) = st.layout_route("view");
    state.set_redirect(&route, params);
}

/// Saves the sections of a form's storage to the tempstore
/// (`LayoutTempstoreRepository::set()`).
async fn store(
    st: &mut SectionStorage,
    ctx: &PageContext,
    req: &ControllerRequest,
) -> rupal_form::Result<()> {
    st.save_tempstore(ctx, req).await.map_err(form_err)
}

/// A page from a render array.
fn page(build: &PhpArray, title: Option<Value>) -> Result<ControllerResponse, PageError> {
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(build)?,
        title,
        parameters: Vec::new(),
    })))
}

/// The layout definition of a plugin from the snapshot.
fn layout_regions(layout_id: &str) -> Result<Vec<(&'static str, &'static str)>, PageError> {
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))
        .ok_or_else(|| PageError::Setup("no request context".into()))?;
    let definition = snapshot.plugins::<Layout>().get_definition(layout_id)?;
    Ok(definition.definition.regions.to_vec())
}

// Layout icons ------------------------------------------------------------------

/// The layouts that `ChooseSectionController` lists
/// (`getFilteredDefinitions('layout_builder')` of the reference site):
/// ID, label, `icon_map`.
const LAYOUTS: &[(&str, &str, &[&[&str]])] = &[
    ("layout_onecol", "One column", &[&["content"]]),
    (
        "layout_twocol_section",
        "Two column",
        &[&["first", "second"]],
    ),
    (
        "layout_threecol_section",
        "Three column",
        &[&["first", "second", "third"]],
    ),
    (
        "layout_fourcol_section",
        "Four column",
        &[&["first", "second", "third", "fourth"]],
    ),
    (
        "navigation_layout",
        "Navigation layout",
        &[&["content"], &["footer"]],
    ),
];

/// `SvgIconBuilder::getLength()`.
fn icon_length(regions: usize, length: f64, stroke: f64, padding: f64) -> f64 {
    if regions == 0 {
        return 0.0;
    }
    let n = regions as f64;
    (length - (n - 1.0) * padding - n * stroke) / n
}

/// `SvgIconBuilder::getOffset()`.
fn icon_offset(delta: usize, length: f64, stroke: f64, padding: f64) -> f64 {
    let d = delta as f64;
    (2.0 * d + 1.0) * (stroke / 2.0) + d * (length + padding)
}

/// A number as PHP prints a float of an SVG attribute (`59`, `27.5`).
fn svg_number(v: f64) -> Value {
    Value::str(&format!("{v}"))
}

fn html_tag(tag: &str) -> PhpArray {
    arr(&[("#type", Value::str("html_tag")), ("#tag", Value::str(tag))])
}

/// `LayoutDefinition::getIcon(60, 80, 1, 3)` (`SvgIconBuilder::build()`).
pub fn layout_icon(id: &str, label: &str, rows: &[&[&str]]) -> PhpArray {
    let (width, height, stroke, padding) = (60.0, 80.0, 1.0, 3.0);
    let mut rects: Vec<(&str, [f64; 4])> = Vec::new();
    let row_height = icon_length(rows.len(), height, stroke, padding);
    for (row, cols) in rows.iter().enumerate() {
        let column_width = icon_length(cols.len(), width, stroke, padding);
        let y = icon_offset(row, row_height, stroke, padding);
        for (col, region) in cols.iter().enumerate() {
            let x = icon_offset(col, column_width, stroke, padding);
            match rects.iter_mut().find(|(r, _)| r == region) {
                None => rects.push((region, [x, y, column_width, row_height])),
                Some((_, rect)) => {
                    rect[2] = column_width + (x - rect[0]);
                    rect[3] = row_height + (y - rect[1]);
                }
            }
        }
    }
    let mut build = html_tag("svg");
    build.insert(
        "#attributes",
        Value::Array(arr(&[
            ("width", Value::Int(60)),
            ("height", Value::Int(80)),
            (
                "class",
                list(&[
                    "layout-icon".to_owned(),
                    rupal_component::html::get_class(&format!("layout-icon--{id}")),
                ]),
            ),
        ])),
    );
    let mut title = html_tag("title");
    title.insert("#value", Value::str(label));
    build.insert("title", Value::Array(title));
    let mut regions = PhpArray::new();
    for (region, [x, y, w, h]) in rects {
        let mut g = html_tag("g");
        let mut title = html_tag("title");
        title.insert("#value", Value::str(region));
        g.insert("title", Value::Array(title));
        let mut rect = html_tag("rect");
        rect.insert(
            "#attributes",
            Value::Array(arr(&[
                ("x", svg_number(x)),
                ("y", svg_number(y)),
                ("width", svg_number(w)),
                ("height", svg_number(h)),
                ("stroke-width", Value::Int(1)),
                (
                    "class",
                    list(&[
                        "layout-icon__region".to_owned(),
                        rupal_component::html::get_class(&format!("layout-icon__region--{region}")),
                    ]),
                ),
            ])),
        );
        g.insert("rect", Value::Array(rect));
        regions.insert(region, Value::Array(g));
    }
    build.insert("region", Value::Array(regions));
    build
}

// ChooseSectionController -----------------------------------------------------

async fn choose_section(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    let mut items = PhpArray::new();
    for (id, label, rows) in LAYOUTS {
        if *id == "navigation_layout" && !ctx.module_exists("navigation") {
            continue;
        }
        let label = t_str(label, &[]);
        let title = arr(&[
            ("icon", Value::Array(layout_icon(id, &label, rows))),
            (
                "label",
                Value::Array(arr(&[
                    ("#type", Value::str("container")),
                    ("#children", Value::str(&label)),
                ])),
            ),
        ]);
        items.insert(
            *id,
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::Array(title)),
                (
                    "#url",
                    storage_url(
                        "layout_builder.configure_section",
                        &st,
                        &[
                            ("delta", Value::Int(delta_int(delta))),
                            ("plugin_id", Value::str(id)),
                        ],
                    ),
                ),
            ])),
        );
    }
    let build = arr(&[(
        "layouts",
        Value::Array(arr(&[
            ("#theme", Value::str("item_list__layouts")),
            ("#items", Value::Array(items)),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("class", list(&["layout-selection"])),
                    (
                        "data-layout-builder-target-highlight-id",
                        Value::str(&format!("section-{delta}")),
                    ),
                ])),
            ),
        ])),
    )]);
    page(&build, None)
}

// ConfigureSectionForm ----------------------------------------------------------

/// `MultiWidthLayoutBase::getWidthOptions()`.
fn width_options(layout_id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match layout_id {
        "layout_twocol_section" => Some(&[
            ("50-50", "50%/50%"),
            ("33-67", "33%/67%"),
            ("67-33", "67%/33%"),
            ("25-75", "25%/75%"),
            ("75-25", "75%/25%"),
        ]),
        "layout_threecol_section" => Some(&[
            ("25-50-25", "25%/50%/25%"),
            ("33-34-33", "33%/34%/33%"),
            ("25-25-50", "25%/25%/50%"),
            ("50-25-25", "50%/25%/25%"),
        ]),
        _ => None,
    }
}

/// `LayoutDefault::setConfiguration()`: the default configuration merged
/// with the settings (`label`, then `column_widths` of the multi-width
/// layouts, then the other keys).
pub(crate) fn layout_configuration(layout_id: &str, settings: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    out.insert(
        "label",
        settings.get("label").cloned().unwrap_or(Value::str("")),
    );
    if let Some(options) = width_options(layout_id) {
        let default = if layout_id == "layout_twocol_section" {
            "50-50"
        } else {
            options.first().map(|(k, _)| *k).unwrap_or_default()
        };
        out.insert(
            "column_widths",
            settings
                .get("column_widths")
                .cloned()
                .unwrap_or(Value::str(default)),
        );
    }
    for (k, v) in settings.iter() {
        if out.get(k.clone()).is_none() {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `ConfigureSectionForm`.
#[derive(Debug, Clone)]
pub struct ConfigureSectionForm {
    st: SectionStorage,
    delta: usize,
    /// `NULL` plugin ID: the update of an existing section.
    plugin_id: Option<String>,
    ctx: Arc<PageContext>,
    req: Arc<ControllerRequest>,
}

impl ConfigureSectionForm {
    /// `getCurrentSection()`.
    fn section(&self) -> Result<Section, PageError> {
        match &self.plugin_id {
            None => self.st.section(self.delta).cloned(),
            Some(id) => Ok(Section {
                layout_id: id.clone(),
                layout_settings: PhpArray::new(),
                components: Vec::new(),
                third_party_settings: PhpArray::new(),
            }),
        }
    }
}

#[async_trait]
impl FormInterface for ConfigureSectionForm {
    fn form_id(&self) -> String {
        "layout_builder_configure_section".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let section = self.section().map_err(form_err)?;
        let config = layout_configuration(&section.layout_id, &section.layout_settings);
        let label = config.get("label").map(php::to_str).unwrap_or_default();
        if self.plugin_id.is_none() && !label.is_empty() {
            set(
                &mut form,
                "#title",
                t("Configure @section", &[("@section", Value::str(&label))]),
            );
        }
        set(&mut form, "#tree", Value::Bool(true));
        let mut settings = PhpArray::new();
        if let Some(options) = width_options(&section.layout_id) {
            let mut o = PhpArray::new();
            for (k, v) in options {
                o.insert(*k, Value::str(v));
            }
            settings.insert(
                "column_widths",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Column widths", &[])),
                    (
                        "#default_value",
                        config.get("column_widths").cloned().unwrap_or(Value::Null),
                    ),
                    ("#options", Value::Array(o)),
                    (
                        "#description",
                        t("Choose the column widths for this layout.", &[]),
                    ),
                ])),
            );
        }
        settings.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Administrative label", &[])),
                ("#default_value", Value::str(&label)),
            ])),
        );
        set(&mut form, "layout_settings", Value::Array(settings));
        let submit = if self.plugin_id.is_none() {
            t("Update", &[])
        } else {
            t("Add section", &[])
        };
        php::arr_mut(&mut form, "actions").insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", submit),
                ("#button_type", Value::str("primary")),
            ])),
        );
        let highlight = if self.plugin_id.is_none() {
            format!("section-update-{}", self.delta)
        } else {
            format!("section-{}", self.delta)
        };
        php::arr_mut(&mut form, "#attributes").insert(
            "data-layout-builder-target-highlight-id",
            Value::str(&highlight),
        );
        current_path_is_admin(&mut form);
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut section = self.section().map_err(form_err)?;
        let mut config = layout_configuration(&section.layout_id, &section.layout_settings);
        let value = |k: &str| {
            state
                .get_value_at(&[ArrayKey::from("layout_settings"), ArrayKey::from(k)])
                .cloned()
        };
        // LayoutDefault::submitConfigurationForm(), then the column widths.
        config.insert("label", value("label").unwrap_or(Value::Null));
        if width_options(&section.layout_id).is_some() {
            config.insert(
                "column_widths",
                value("column_widths").unwrap_or(Value::Null),
            );
        }
        // setContextMapping(array_filter([])).
        config.insert("context_mapping", Value::Array(PhpArray::new()));
        section.layout_settings = config;
        let mut st = self.st.clone();
        match &self.plugin_id {
            None => {
                let target = st
                    .sections
                    .get_mut(self.delta)
                    .ok_or_else(|| rupal_form::FormError::Logic("the section vanished".into()))?;
                *target = section;
            }
            Some(_) => insert_section(&mut st.sections, self.delta, section),
        }
        store(&mut st, &self.ctx, &self.req).await?;
        redirect_to_layout(&st, state);
        Ok(())
    }
}

/// `SectionListTrait::insertSection()` (a blank section list is cleared
/// first; deltas past the end append).
fn insert_section(sections: &mut Vec<Section>, delta: usize, section: Section) {
    if sections.len() == 1 && sections[0].layout_id == "layout_builder_blank" {
        sections.clear();
    }
    let at = delta.min(sections.len());
    sections.insert(at, section);
}

async fn configure_section(
    ctx: &Arc<PageContext>,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    let plugin_id = text_param(ctx, "plugin_id");
    match &plugin_id {
        None => {
            st.section(delta)?;
        }
        Some(id) if !LAYOUTS.iter().any(|(l, _, _)| l == id) => {
            return Err(PageError::NotImplemented(format!("layout plugin {id}")));
        }
        Some(_) => {}
    }
    let form = ConfigureSectionForm {
        st,
        delta,
        plugin_id,
        ctx: Arc::clone(ctx),
        req: Arc::clone(req),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await
}

// RemoveSectionForm and RemoveBlockForm -----------------------------------------

/// `RemoveSectionForm` and `RemoveBlockForm` (`LayoutRebuildConfirmFormBase`).
#[derive(Debug, Clone)]
pub struct RemoveForm {
    st: SectionStorage,
    delta: usize,
    /// The block of `RemoveBlockForm`.
    uuid: Option<String>,
    question: Value,
    ctx: Arc<PageContext>,
    req: Arc<ControllerRequest>,
}

#[async_trait]
impl FormInterface for RemoveForm {
    fn form_id(&self) -> String {
        if self.uuid.is_some() {
            "layout_builder_remove_block".into()
        } else {
            "layout_builder_remove_section".into()
        }
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        current_path_is_admin(&mut form);
        Ok(confirm_form(
            form,
            self.question.clone(),
            t("This action cannot be undone.", &[]),
            t("Remove", &[]),
            &layout_url(&self.st),
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut st = self.st.clone();
        if st.sections.len() == 1 && st.sections[0].layout_id == "layout_builder_blank" {
            st.sections.clear();
        }
        match &self.uuid {
            None => {
                if self.delta < st.sections.len() {
                    st.sections.remove(self.delta);
                }
            }
            Some(uuid) => {
                if let Some(s) = st.sections.get_mut(self.delta) {
                    s.components.retain(|c| &c.uuid != uuid);
                }
            }
        }
        store(&mut st, &self.ctx, &self.req).await?;
        redirect_to_layout(&st, state);
        Ok(())
    }
}

async fn remove_page(
    ctx: &Arc<PageContext>,
    req: &Arc<ControllerRequest>,
    block: bool,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    let section = st.section(delta)?;
    let (uuid, question) = if block {
        let uuid = text_param(ctx, "uuid").ok_or(PageError::NotFound)?;
        let c = component(section, &uuid)?;
        let label = block_label(c, &st, ctx)?;
        (
            Some(uuid),
            t(
                "Are you sure you want to remove the @label block?",
                &[("@label", Value::str(&label))],
            ),
        )
    } else {
        let label = section
            .layout_settings
            .get("label")
            .map(php::to_str)
            .unwrap_or_default();
        let question = if label.is_empty() {
            t(
                "Are you sure you want to remove section @section?",
                &[("@section", Value::Int(delta_int(delta) + 1))],
            )
        } else {
            t(
                "Are you sure you want to remove @section?",
                &[("@section", Value::str(&label))],
            )
        };
        (None, question)
    };
    let form = RemoveForm {
        st,
        delta,
        uuid,
        question,
        ctx: Arc::clone(ctx),
        req: Arc::clone(req),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await
}

// Blocks ------------------------------------------------------------------------

/// A component of a section by UUID (`getComponent()`, 404 when missing).
fn component<'a>(section: &'a Section, uuid: &str) -> Result<&'a SectionComponent, PageError> {
    section
        .components
        .iter()
        .find(|c| c.uuid == uuid)
        .ok_or(PageError::NotFound)
}

/// The `admin_label` of a block plugin: recorded plugin definitions, field
/// blocks (the field's label) and the `links` extra field.
fn admin_label(plugin_id: &str, st: &SectionStorage, ctx: &PageContext) -> Option<String> {
    let base = plugin_id.split(':').next().unwrap_or_default();
    match base {
        "field_block" => {
            let field = plugin_id.rsplit(':').next().unwrap_or_default();
            rupal_module_node::view::bundle_fields(&ctx.config, &st.bundle)
                .ok()?
                .into_iter()
                .find(|f| f.name == field)
                .map(|f| f.label.unwrap_or_else(|| field.to_owned()))
        }
        "extra_field_block" => Some(t_str("Links", &[])),
        _ => rupal_module_block::admin::plugin_definitions()
            .into_iter()
            .find(|d| d.id == plugin_id)
            .map(|d| t_str(&d.admin_label, &[])),
    }
}

/// `BlockPluginTrait::label()`: the configured label, else the
/// `admin_label`.
fn block_label(
    c: &SectionComponent,
    st: &SectionStorage,
    ctx: &PageContext,
) -> Result<String, PageError> {
    let label = c
        .configuration
        .get("label")
        .map(php::to_str)
        .unwrap_or_default();
    if !label.is_empty() {
        return Ok(label);
    }
    admin_label(&c.plugin_id(), st, ctx)
        .ok_or_else(|| PageError::NotImplemented(format!("block plugin {}", c.plugin_id())))
}

/// The plugin blocks whose configuration form is `BlockPluginTrait`'s alone
/// (no `blockForm()`), with the `label_display` of their
/// `defaultConfiguration()`.
fn simple_block(plugin_id: &str) -> Option<Value> {
    match plugin_id {
        "system_powered_by_block" => Some(Value::str("0")),
        "system_breadcrumb_block"
        | "system_clear_cache_block"
        | "user_login_block"
        | "announce_block" => Some(Value::str("visible")),
        _ => None,
    }
}

/// The blocks of the "Choose a block" list:
/// `getFilteredDefinitions('layout_builder', ...)` of a node bundle
/// (category, plugin ID, admin label), sorted like
/// `getSortedDefinitions()`.
async fn block_choices(
    ctx: &PageContext,
    req: &ControllerRequest,
    st: &SectionStorage,
) -> Result<Vec<(String, String, String)>, PageError> {
    const HIDDEN: &[&str] = &[
        "help_block",
        "system_messages_block",
        "system_main_block",
        "page_title_block",
        "local_tasks_block",
        "local_actions_block",
        "broken",
    ];
    let mut out: Vec<(String, String, String)> = rupal_module_block::admin::plugin_definitions()
        .into_iter()
        .filter(|d| {
            !HIDDEN.contains(&d.id.as_str())
                && !d.id.starts_with("inline_block:")
                && (d.provider == "core" || ctx.module_exists(&d.provider))
        })
        .map(|d| {
            (
                t_str(&d.category, &[]),
                d.id.clone(),
                t_str(&d.admin_label, &[]),
            )
        })
        .collect();
    if ctx.module_exists("block_content") {
        let modules = vec!["block_content".to_owned()];
        for d in rupal_module_block::admin::content_block_definitions(&req.services.conn, &modules)
            .await
            .map_err(setup)?
        {
            out.push((t_str(&d.category, &[]), d.id, d.admin_label));
        }
    }
    // FieldBlockDeriver / ExtraFieldBlockDeriver of the bundle: fields with
    // formatters.
    let category = t_str("@entity fields", &[("@entity", Value::str("Content"))]);
    for f in rupal_module_node::view::bundle_fields(&ctx.config, &st.bundle)? {
        if matches!(
            f.field_type.as_str(),
            "uuid" | "path" | "layout_section" | "map" | "password"
        ) {
            continue;
        }
        let label = f.label.clone().unwrap_or_else(|| f.name.clone());
        out.push((
            category.clone(),
            format!("field_block:node:{}:{}", st.bundle, f.name),
            label,
        ));
    }
    out.push((
        category,
        format!("extra_field_block:node:{}:links", st.bundle),
        t_str("Links", &[]),
    ));
    let cmp = |a: &str, b: &str| rupal_config::entity::strnatcasecmp(a.as_bytes(), b.as_bytes());
    out.sort_by(|a, b| cmp(&a.0, &b.0).then_with(|| cmp(&a.2, &b.2)));
    Ok(out)
}

async fn choose_block(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    st.section(delta)?;
    let region = text_param(ctx, "region").ok_or(PageError::NotFound)?;
    let mut build = PhpArray::new();
    if ctx.module_exists("block_content") {
        let types: Vec<String> = ctx
            .config
            .objects
            .keys()
            .filter_map(|n| n.strip_prefix("block_content.type."))
            .map(str::to_owned)
            .collect();
        let url = match types.as_slice() {
            [] => None,
            [one] => Some(storage_url(
                "layout_builder.add_block",
                &st,
                &[
                    ("delta", Value::Int(delta_int(delta))),
                    ("region", Value::str(&region)),
                    ("plugin_id", Value::str(&format!("inline_block:{one}"))),
                ],
            )),
            _ => Some(storage_url(
                "layout_builder.choose_inline_block",
                &st,
                &[
                    ("delta", Value::Int(delta_int(delta))),
                    ("region", Value::str(&region)),
                ],
            )),
        };
        if let Some(url) = url {
            build.insert(
                "add_block",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#url", url),
                    (
                        "#title",
                        t(
                            "Create @entity_type",
                            &[("@entity_type", Value::str("content block"))],
                        ),
                    ),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["inline-block-create-button"]))])),
                    ),
                    (
                        "#access",
                        Value::Bool(ctx.account.has_permission("create and edit custom blocks")),
                    ),
                ])),
            );
        }
    }
    // Form elements outside a form: the element info defaults only (no
    // #process, no name), like PHP.
    let mut filter = arr(&[
        ("#type", Value::str("search")),
        ("#title", t("Filter by block name", &[])),
        ("#title_display", Value::str("invisible")),
        ("#size", Value::Int(30)),
        ("#placeholder", t("Filter by block name", &[])),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&["js-layout-builder-filter"])),
                (
                    "title",
                    t("Enter a part of the block name to filter by.", &[]),
                ),
            ])),
        ),
    ]);
    rupal_form::admin_elements::with_element_info(&mut filter, "search", &ctx.theme);
    build.insert("filter", Value::Array(filter));
    let mut categories = arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[
                (
                    "class",
                    list(&["block-categories", "js-layout-builder-categories"]),
                ),
                (
                    "data-layout-builder-target-highlight-id",
                    Value::str(&format!("block-{delta}-{region}")),
                ),
            ])),
        ),
    ]);
    for (category, id, label) in block_choices(ctx, req, &st).await? {
        if !matches!(categories.get(category.as_str()), Some(Value::Array(_))) {
            let mut details = arr(&[
                ("#type", Value::str("details")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["js-layout-builder-category"]))])),
                ),
                ("#open", Value::Bool(true)),
                ("#title", Value::str(&category)),
                (
                    "links",
                    Value::Array(arr(&[
                        ("#theme", Value::str("links")),
                        ("#links", Value::Array(PhpArray::new())),
                    ])),
                ),
            ]);
            rupal_form::admin_elements::with_element_info(&mut details, "details", &ctx.theme);
            categories.insert(category.as_str(), Value::Array(details));
        }
        let Some(Value::Array(details)) = categories.get_mut(category.as_str()) else {
            continue;
        };
        let links = php::arr_mut(php::arr_mut(details, "links"), "#links");
        links.push(Value::Array(arr(&[
            ("title", Value::str(&label)),
            (
                "url",
                storage_url(
                    "layout_builder.add_block",
                    &st,
                    &[
                        ("delta", Value::Int(delta_int(delta))),
                        ("region", Value::str(&region)),
                        ("plugin_id", Value::str(&id)),
                    ],
                ),
            ),
            (
                "attributes",
                Value::Array(arr(&[("class", list(&["js-layout-builder-block-link"]))])),
            ),
        ])));
    }
    build.insert("block_categories", Value::Array(categories));
    page(&build, None)
}

/// `AddBlockForm` and `UpdateBlockForm` (`ConfigureBlockFormBase`) of the
/// plugin blocks of [`simple_block`].
#[derive(Debug, Clone)]
pub struct ConfigureBlockForm {
    st: SectionStorage,
    delta: usize,
    region: String,
    /// The component: a new one (add) or the stored one (update).
    component: SectionComponent,
    update: bool,
    admin_label: String,
    default_label_display: Value,
    provider: String,
    ctx: Arc<PageContext>,
    req: Arc<ControllerRequest>,
}

impl ConfigureBlockForm {
    /// `BlockPluginTrait::setConfiguration()`: `baseConfigurationDefaults()`
    /// and `defaultConfiguration()` merged with the configuration.
    fn configuration(&self) -> PhpArray {
        let c = &self.component.configuration;
        let mut out = arr(&[
            (
                "id",
                c.get("id")
                    .cloned()
                    .unwrap_or(Value::str(&self.component.plugin_id())),
            ),
            ("label", c.get("label").cloned().unwrap_or(Value::str(""))),
            (
                "label_display",
                c.get("label_display")
                    .cloned()
                    .unwrap_or(self.default_label_display.clone()),
            ),
            (
                "provider",
                c.get("provider")
                    .cloned()
                    .unwrap_or(Value::str(&self.provider)),
            ),
        ]);
        for (k, v) in c.iter() {
            if out.get(k.clone()).is_none() {
                out.insert(k.clone(), v.clone());
            }
        }
        out
    }
}

#[async_trait]
impl FormInterface for ConfigureBlockForm {
    fn form_id(&self) -> String {
        if self.update {
            "layout_builder_update_block".into()
        } else {
            "layout_builder_add_block".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("layout_builder_configure_block".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let highlight = if self.update {
            self.component.uuid.clone()
        } else {
            format!("block-{}-{}", self.delta, self.region)
        };
        php::arr_mut(&mut form, "#attributes").insert(
            "data-layout-builder-target-highlight-id",
            Value::str(&highlight),
        );
        set(&mut form, "#tree", Value::Bool(true));
        let config = self.configuration();
        let label = config.get("label").map(php::to_str).unwrap_or_default();
        let label = if label.is_empty() {
            self.admin_label.clone()
        } else {
            label
        };
        let display = config
            .get("label_display")
            .map(php::to_str)
            .unwrap_or_default();
        // BlockPluginTrait::buildConfigurationForm().
        let settings = arr(&[
            (
                "provider",
                Value::Array(arr(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::str(&self.provider)),
                ])),
            ),
            (
                "admin_label",
                Value::Array(arr(&[
                    ("#type", Value::str("item")),
                    ("#title", t("Block description", &[])),
                    ("#plain_text", Value::str(&self.admin_label)),
                ])),
            ),
            (
                "label",
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Title", &[])),
                    ("#maxlength", Value::Int(255)),
                    ("#default_value", Value::str(&label)),
                    ("#required", Value::Bool(true)),
                ])),
            ),
            (
                "label_display",
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Display title", &[])),
                    ("#default_value", Value::Bool(display == "visible")),
                    ("#return_value", Value::str("visible")),
                ])),
            ),
        ]);
        set(&mut form, "settings", Value::Array(settings));
        let submit = if self.update {
            t("Update", &[])
        } else {
            t("Add block", &[])
        };
        php::arr_mut(&mut form, "actions").insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", submit),
                ("#button_type", Value::str("primary")),
            ])),
        );
        current_path_is_admin(&mut form);
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value = |k: &str| {
            state
                .get_value_at(&[ArrayKey::from("settings"), ArrayKey::from(k)])
                .cloned()
                .unwrap_or(Value::Null)
        };
        // BlockPluginTrait::submitConfigurationForm(), then
        // setContextMapping(array_filter([])).
        let mut config = self.configuration();
        config.insert("label", value("label"));
        config.insert("label_display", value("label_display"));
        config.insert("provider", value("provider"));
        config.insert("context_mapping", Value::Array(PhpArray::new()));
        let mut st = self.st.clone();
        let section = st
            .sections
            .get_mut(self.delta)
            .ok_or_else(|| rupal_form::FormError::Logic("the section vanished".into()))?;
        if self.update {
            if let Some(c) = section
                .components
                .iter_mut()
                .find(|c| c.uuid == self.component.uuid)
            {
                c.configuration = config;
            }
        } else {
            // Section::appendComponent(): the next highest weight.
            let mut c = self.component.clone();
            c.configuration = config;
            c.weight = section
                .components
                .iter()
                .filter(|x| x.region == c.region)
                .map(|x| x.weight)
                .max()
                .map_or(0, |w| w + 1);
            section.components.push(c);
        }
        store(&mut st, &self.ctx, &self.req).await?;
        redirect_to_layout(&st, state);
        Ok(())
    }
}

async fn configure_block(
    ctx: &Arc<PageContext>,
    req: &Arc<ControllerRequest>,
    update: bool,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    let section = st.section(delta)?;
    let region = text_param(ctx, "region").ok_or(PageError::NotFound)?;
    let component = if update {
        let uuid = text_param(ctx, "uuid").ok_or(PageError::NotFound)?;
        component(section, &uuid)?.clone()
    } else {
        let plugin_id = text_param(ctx, "plugin_id").ok_or(PageError::NotFound)?;
        SectionComponent {
            uuid: rupal_component::uuid::generate(),
            region: region.clone(),
            configuration: arr(&[("id", Value::str(&plugin_id))]),
            weight: 0,
            additional: PhpArray::new(),
        }
    };
    let plugin_id = component.plugin_id();
    let default_label_display = simple_block(&plugin_id).ok_or_else(|| {
        PageError::NotImplemented(format!("layout builder configuration form of {plugin_id}"))
    })?;
    let definition = rupal_module_block::admin::plugin_definitions()
        .into_iter()
        .find(|d| d.id == plugin_id)
        .ok_or(PageError::NotFound)?;
    if !(definition.provider == "core" || ctx.module_exists(&definition.provider)) {
        return Err(PageError::NotFound);
    }
    let form = ConfigureBlockForm {
        st,
        delta,
        region,
        component,
        update,
        admin_label: t_str(&definition.admin_label, &[]),
        default_label_display,
        provider: definition.provider,
        ctx: Arc::clone(ctx),
        req: Arc::clone(req),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await
}

// MoveBlockForm -----------------------------------------------------------------

/// `MoveBlockForm` (no redirect: the form page again).
#[derive(Debug, Clone)]
pub struct MoveBlockForm {
    st: SectionStorage,
    delta: usize,
    region: String,
    uuid: String,
    /// Block labels by UUID.
    labels: Vec<(String, String)>,
    ctx: Arc<PageContext>,
    req: Arc<ControllerRequest>,
}

impl MoveBlockForm {
    fn label(&self, uuid: &str) -> String {
        self.labels
            .iter()
            .find(|(u, _)| u == uuid)
            .map(|(_, l)| l.clone())
            .unwrap_or_default()
    }

    /// `getComponentsByRegion()` of the selected region (sorted by weight),
    /// with the moved block when it is in another section.
    fn table_components(&self) -> Vec<SectionComponent> {
        let Some(section) = self.st.sections.get(self.delta) else {
            return Vec::new();
        };
        let mut components: Vec<SectionComponent> = section
            .components_by_region(&self.region)
            .into_iter()
            .cloned()
            .collect();
        if !components.iter().any(|c| c.uuid == self.uuid)
            && let Some(c) = section.components.iter().find(|c| c.uuid == self.uuid)
        {
            components.push(c.clone());
        }
        components
    }
}

#[async_trait]
impl FormInterface for MoveBlockForm {
    fn form_id(&self) -> String {
        "layout_builder_block_move".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        php::arr_mut(&mut form, "#attributes").insert(
            "data-layout-builder-target-highlight-id",
            Value::str(&self.uuid),
        );
        let mut options = PhpArray::new();
        for (d, section) in self.st.sections.iter().enumerate() {
            let label = section
                .layout_settings
                .get("label")
                .map(php::to_str)
                .unwrap_or_default();
            let section_label = if label.is_empty() {
                t_str(
                    "Section: @delta",
                    &[("@delta", Value::Int(delta_int(d) + 1))],
                )
            } else {
                label
            };
            let mut group = match options.get(section_label.as_str()) {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            for (region, region_label) in layout_regions(&section.layout_id).map_err(form_err)? {
                group.insert(
                    format!("{d}:{region}").as_str(),
                    t(
                        "@section, Region: @region",
                        &[
                            ("@section", Value::str(&section_label)),
                            ("@region", Value::str(&t_str(region_label, &[]))),
                        ],
                    ),
                );
            }
            options.insert(section_label.as_str(), Value::Array(group));
        }
        set(
            &mut form,
            "region",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#options", Value::Array(options)),
                ("#title", t("Region", &[])),
                (
                    "#default_value",
                    Value::str(&format!("{}:{}", self.delta, self.region)),
                ),
                // The AJAX submission of a region change answers 501
                // (`is_ajax()`).
                (
                    "#ajax",
                    Value::Array(arr(&[
                        ("wrapper", Value::str("layout-builder-components-table")),
                        ("callback", Value::str("::getComponentsWrapper")),
                    ])),
                ),
            ])),
        );
        let components = self.table_components();
        // `#header` and `#tabledrag` are lists (integer keys).
        let mut header = PhpArray::new();
        header.push(t("Block label", &[]));
        header.push(t("Weight", &[]));
        let mut tabledrag = PhpArray::new();
        tabledrag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("table-sort-weight")),
        ])));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            ("#tabledrag", Value::Array(tabledrag)),
            (
                "#theme_wrappers",
                Value::Array(arr(&[(
                    "container",
                    Value::Array(arr(&[(
                        "#attributes",
                        Value::Array(arr(&[
                            ("id", Value::str("layout-builder-components-table")),
                            ("class", list(&["layout-builder-components-table"])),
                            (
                                "aria-label",
                                t(
                                    "Blocks in Section: @section, Region: @region",
                                    &[
                                        ("@section", Value::Int(delta_int(self.delta) + 1)),
                                        ("@region", Value::str(&self.region)),
                                    ],
                                ),
                            ),
                        ])),
                    )])),
                )])),
            ),
        ]);
        // round(count / 2).
        let weight_delta = i64::try_from(components.len().div_ceil(2)).unwrap_or(0);
        for c in &components {
            let label = self.label(&c.uuid);
            let current = c.uuid == self.uuid;
            let mut row_classes = vec!["draggable", "layout-builder-components-table__row"];
            let mut label_classes = vec!["layout-builder-components-table__block-label"];
            let markup = if current {
                label_classes.push("layout-builder-components-table__block-label--current");
                row_classes.push("layout-builder-components-table__row--current");
                t("@label (current)", &[("@label", Value::str(&label))])
            } else {
                Value::str(&label)
            };
            table.insert(
                c.uuid.as_str(),
                Value::Array(arr(&[
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&row_classes))])),
                    ),
                    (
                        "label",
                        Value::Array(arr(&[
                            (
                                "#wrapper_attributes",
                                Value::Array(arr(&[("class", list(&label_classes))])),
                            ),
                            ("#markup", markup),
                        ])),
                    ),
                    (
                        "weight",
                        Value::Array(arr(&[
                            ("#type", Value::str("weight")),
                            ("#default_value", Value::Int(c.weight)),
                            (
                                "#title",
                                t("Weight for @block block", &[("@block", Value::str(&label))]),
                            ),
                            ("#title_display", Value::str("invisible")),
                            (
                                "#attributes",
                                Value::Array(arr(&[("class", list(&["table-sort-weight"]))])),
                            ),
                            ("#delta", Value::Int(weight_delta)),
                        ])),
                    ),
                ])),
            );
        }
        php::arr_mut(&mut form, "components_wrapper").insert("components", Value::Array(table));
        php::arr_mut(&mut form, "actions").insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Move", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        php::arr_mut(&mut form, "#attributes").insert(
            "data-add-layout-builder-wrapper",
            Value::str("layout-builder--move-blocks-active"),
        );
        set(
            &mut form,
            "#title",
            t(
                "Move the @block_label block",
                &[("@block_label", Value::str(&self.label(&self.uuid)))],
            ),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (delta, region) = match state.get_value("region").map(php::to_str) {
            Some(v) => {
                let (d, r) = v.split_once(':').unwrap_or((v.as_str(), ""));
                (d.parse::<usize>().unwrap_or(0), r.to_owned())
            }
            None => (self.delta, self.region.clone()),
        };
        let mut st = self.st.clone();
        if delta >= st.sections.len() {
            return Err(rupal_form::FormError::Logic(format!(
                "invalid section delta {delta}"
            )));
        }
        let original = st
            .sections
            .get_mut(self.delta)
            .ok_or_else(|| rupal_form::FormError::Logic("the section vanished".into()))?;
        let pos = original
            .components
            .iter()
            .position(|c| c.uuid == self.uuid)
            .ok_or_else(|| rupal_form::FormError::Logic("the block vanished".into()))?;
        if delta != self.delta {
            // removeComponent() + insertComponent(0, ...): first of the
            // region.
            let mut c = original.components.remove(pos);
            c.region = region.clone();
            let target = &mut st.sections[delta];
            let order: Vec<String> = target
                .components_by_region(&region)
                .into_iter()
                .map(|x| x.uuid.clone())
                .collect();
            // The weight of the first component, then +1 for each of the
            // others in order; an empty region: appendComponent().
            let mut weight = order
                .first()
                .and_then(|u| target.components.iter().find(|x| &x.uuid == u))
                .map_or(0, |x| x.weight);
            c.weight = weight;
            for u in &order {
                weight += 1;
                if let Some(x) = target.components.iter_mut().find(|x| &x.uuid == u) {
                    x.weight = weight;
                }
            }
            target.components.push(c);
        } else {
            original.components[pos].region = region.clone();
        }
        // setWeight() of the rows of the table.
        if let Some(Value::Array(rows)) = state.get_value("components") {
            let section = &mut st.sections[delta];
            for (uuid, info) in rows.iter() {
                let uuid = php::key_str(uuid);
                let weight = match info {
                    Value::Array(a) => a.get("weight").map(php::to_str),
                    _ => None,
                };
                if let (Some(c), Some(w)) = (
                    section.components.iter_mut().find(|c| c.uuid == uuid),
                    weight.and_then(|w| w.parse::<i64>().ok()),
                ) {
                    c.weight = w;
                }
            }
        }
        store(&mut st, &self.ctx, &self.req).await?;
        Ok(())
    }
}

async fn move_block(
    ctx: &Arc<PageContext>,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let st = load(ctx, req).await?;
    let delta = delta_param(ctx)?;
    let region = text_param(ctx, "region").ok_or(PageError::NotFound)?;
    let uuid = text_param(ctx, "uuid").ok_or(PageError::NotFound)?;
    component(st.section(delta)?, &uuid)?;
    let mut labels = Vec::new();
    for section in &st.sections {
        for c in &section.components {
            labels.push((c.uuid.clone(), block_label(c, &st, ctx)?));
        }
    }
    let form = MoveBlockForm {
        st,
        delta,
        region,
        uuid,
        labels,
        ctx: Arc::clone(ctx),
        req: Arc::clone(req),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await
}

// Controller plugins --------------------------------------------------------------

macro_rules! lb_controller {
    ($name:ident, $id:literal, $doc:literal, |$ctx:ident, $req:ident| $body:expr) => {
        #[doc = $doc]
        #[plugin(Controller, id = $id, definition = ControllerDefinition { callable: Cow::Borrowed($id) })]
        #[derive(Debug)]
        pub struct $name;

        impl CreatePlugin<Controller> for $name {
            fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }

        impl HtmlController for $name {
            fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
                Err(needs_request())
            }

            fn handle<'a>(
                &'a self,
                $ctx: &'a PageContext,
                $req: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move { $body })
            }
        }
    };
}

/// A page context the forms can keep (they outlive the handler's borrow).
fn shared(ctx: &PageContext) -> Arc<PageContext> {
    Arc::new(ctx.clone())
}

lb_controller!(
    ChooseSectionController,
    "Drupal\\layout_builder\\Controller\\ChooseSectionController.build",
    "`ChooseSectionController::build()` (`layout_builder.choose_section`).",
    |ctx, req| choose_section(ctx, req).await
);

lb_controller!(
    ConfigureSectionController,
    "Drupal\\layout_builder\\Form\\ConfigureSectionForm",
    "`ConfigureSectionForm` (`layout_builder.configure_section`).",
    |ctx, req| configure_section(&shared(ctx), req).await
);

lb_controller!(
    RemoveSectionController,
    "Drupal\\layout_builder\\Form\\RemoveSectionForm",
    "`RemoveSectionForm` (`layout_builder.remove_section`).",
    |ctx, req| remove_page(&shared(ctx), req, false).await
);

lb_controller!(
    ChooseBlockController,
    "Drupal\\layout_builder\\Controller\\ChooseBlockController.build",
    "`ChooseBlockController::build()` (`layout_builder.choose_block`).",
    |ctx, req| choose_block(ctx, req).await
);

lb_controller!(
    AddBlockController,
    "Drupal\\layout_builder\\Form\\AddBlockForm",
    "`AddBlockForm` (`layout_builder.add_block`).",
    |ctx, req| configure_block(&shared(ctx), req, false).await
);

lb_controller!(
    UpdateBlockController,
    "Drupal\\layout_builder\\Form\\UpdateBlockForm",
    "`UpdateBlockForm` (`layout_builder.update_block`).",
    |ctx, req| configure_block(&shared(ctx), req, true).await
);

lb_controller!(
    RemoveBlockController,
    "Drupal\\layout_builder\\Form\\RemoveBlockForm",
    "`RemoveBlockForm` (`layout_builder.remove_block`).",
    |ctx, req| remove_page(&shared(ctx), req, true).await
);

lb_controller!(
    MoveBlockFormController,
    "Drupal\\layout_builder\\Form\\MoveBlockForm",
    "`MoveBlockForm` (`layout_builder.move_block_form`).",
    |ctx, req| move_block(&shared(ctx), req).await
);

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(rows: &[&[&str]]) -> Vec<String> {
        let build = layout_icon("x", "X", rows);
        let Some(Value::Array(regions)) = build.get("region") else {
            return Vec::new();
        };
        regions
            .iter()
            .filter_map(|(_, g)| match g {
                Value::Array(g) => match g.get("rect") {
                    Some(Value::Array(r)) => Some(php::arr(r, "#attributes")),
                    _ => None,
                },
                _ => None,
            })
            .map(|a| {
                ["x", "y", "width", "height"]
                    .iter()
                    .map(|k| php::str_of(&a, k))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect()
    }

    /// The icons of the reference site's "Choose a layout" page.
    #[test]
    fn icons_match_php() {
        assert_eq!(rects(&[&["content"]]), ["0.5,0.5,59,79"]);
        assert_eq!(
            rects(&[&["first", "second"]]),
            ["0.5,0.5,27.5,79", "32,0.5,27.5,79"]
        );
        assert_eq!(
            rects(&[&["first", "second", "third"]]),
            ["0.5,0.5,17,79", "21.5,0.5,17,79", "42.5,0.5,17,79"]
        );
        assert_eq!(
            rects(&[&["first", "second", "third", "fourth"]]),
            [
                "0.5,0.5,11.75,79",
                "16.25,0.5,11.75,79",
                "32,0.5,11.75,79",
                "47.75,0.5,11.75,79"
            ]
        );
        assert_eq!(
            rects(&[&["content"], &["footer"]]),
            ["0.5,0.5,59,37.5", "0.5,42,59,37.5"]
        );
    }

    #[test]
    fn layout_configuration_order() {
        let c = layout_configuration("layout_twocol_section", &PhpArray::new());
        let keys: Vec<String> = c.iter().map(|(k, _)| php::key_str(k)).collect();
        assert_eq!(keys, ["label", "column_widths"]);
        assert_eq!(php::str_of(&c, "column_widths"), "50-50");
        let c = layout_configuration("layout_threecol_section", &PhpArray::new());
        assert_eq!(php::str_of(&c, "column_widths"), "25-50-25");
    }
}
