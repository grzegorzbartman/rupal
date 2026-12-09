//! Rendering of the views that list entities: the `default` style
//! (`views_view_unformatted`) with the `entity:node` row (the node view
//! builder in the row's view mode), the `entity` area (a taxonomy term in
//! the header of the `taxonomy_term` view), the feed icons and head links of
//! attached `feed` displays (`Feed::attachTo()`, `Rss::attachTo()`), and the
//! `rss` style with the `node_rss` row (`views_view_rss`,
//! `views_view_row_rss`) of a `feed` display.

use std::sync::Arc;

use rupal_database::Connection;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_field::definitions::{FieldConfigSet, field_definitions};
use rupal_field::entity_view::{
    FieldDisplayDefault, FieldViewInfo, collect_render_display, field_view,
};
use rupal_field::formatter::{FormatterContext, FormatterEnvironment};
use rupal_form::php;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ClassName, PhpArray, PhpObject, Value};
use rupal_theme::values::{TWIG_METHODS, attribute_value};

use crate::executable::ViewExecutable;

/// The Rupal `#post_render` callback that escapes the rendered RSS item
/// description (Twig autoescape of the string in PHP).
pub const ESCAPE_POST_RENDER: &str = "rupal_views_rss_description_escape";
/// The Rupal `#post_render` callback of an `rss_fields` value: the rendered
/// field without the white space around it (PHP's field template trims),
/// escaped.
pub const RSS_FIELD_POST_RENDER: &str = "rupal_views_rss_field_escape";
/// The Rupal `#post_render` callback of the other `rss_fields` values
/// (title, creator, date, GUID): the rendered field markup trimmed, not
/// escaped again (`preprocessViewsViewRowRss()` prints the markup).
pub const RSS_FIELD_RAW_POST_RENDER: &str = "rupal_views_rss_field_trim";
/// The `#post_render` closure of `PluginBase::viewsTokenReplace()`:
/// `Xss::filterAdmin()`.
pub const XSS_ADMIN_POST_RENDER: &str = "rupal_views_token_replace_filter_admin";

/// The PHP class of term objects in render arrays.
pub const TERM_CLASS: &str = "Drupal\\taxonomy\\Entity\\Term";

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn text_of(e: &ContentEntity, field: &str, property: &str) -> String {
    e.get_value(field, property)
        .and_then(rupal_database::Value::to_php_string)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The `entity:node` row and the `default` style.
// ---------------------------------------------------------------------------

/// `EntityRow::preRender()` + `render()`: the node view builder output of
/// each row (`NodeViewBuilder::view($node, $view_mode)`), in row order, in
/// the translation of `langcode` ([`rendering_langcode`]; `None`: the
/// default translation).
///
/// # Errors
///
/// Database errors and unported formatters.
pub async fn node_row_builds(
    ctx: &PageContext,
    conn: &Connection,
    rows: &[(i64, Option<String>)],
    view_mode: &str,
    langcode: Option<&str>,
) -> Result<Vec<PhpArray>, PageError> {
    // The display's rendering language, else the row's translation. The
    // rows' nodes and the entities they reference load together
    // (`loadMultiple()`).
    let ids: Vec<(i64, Option<&str>)> = rows
        .iter()
        .map(|(nid, row_langcode)| (*nid, langcode.or(row_langcode.as_deref())))
        .collect();
    let pages = rupal_module_node::view::load_entities_in(conn, &ctx.config, "node", &ids).await?;
    let mut out = Vec::with_capacity(rows.len());
    for page in pages.iter().flatten() {
        out.push(rupal_module_node::view::view(ctx, page, view_mode)?);
    }
    // The rows' render cache items in one lookup (the renderer reads each
    // row's item when it renders the row).
    if let Some(cache) = &ctx.render_cache {
        cache
            .preload(&out, &rupal_page::required_cache_contexts(ctx))
            .await;
    }
    Ok(out)
}

/// The `#view` variables the views preprocess callbacks read.
#[must_use]
pub fn view_vars(view: &ViewExecutable) -> PhpArray {
    arr(&[
        ("id", Value::str(&view.config.id)),
        ("current_display", Value::str(&view.display_id)),
    ])
}

/// `Text::render($empty)` (`text`: the content through its text format,
/// `#type processed_text`) and `TextCustom::render($empty)` (`text_custom`:
/// `#markup`) of an area; `None` when the area renders nothing (an empty
/// view and the area's `empty` option off).
///
/// # Errors
///
/// [`PageError::NotImplemented`] for `tokenize` and another plugin.
pub fn text_area(
    item: &crate::handlers::HandlerItem,
    empty: bool,
) -> Result<Option<PhpArray>, PageError> {
    let on = |key: &str| {
        item.options
            .get(key)
            .is_some_and(rupal_typed_data::php::to_bool)
    };
    if empty && !on("empty") {
        return Ok(None);
    }
    if on("tokenize") {
        return Err(PageError::NotImplemented(format!(
            "views area {} with tokenize",
            item.plugin_id
        )));
    }
    match item.plugin_id.as_str() {
        "text" => {
            let content = match item.options.get("content") {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            // `$this->options['content']['format'] ?? filter_default_format()`.
            let Some(format) = content.get("format").filter(|f| !matches!(f, Value::Null)) else {
                return Err(PageError::NotImplemented(
                    "views text area without a format (filter_default_format())".into(),
                ));
            };
            Ok(Some(arr(&[
                ("#type", Value::str("processed_text")),
                (
                    "#text",
                    content.get("value").cloned().unwrap_or(Value::str("")),
                ),
                ("#format", format.clone()),
            ])))
        }
        "text_custom" => Ok(Some(arr(&[("#markup", Value::str(&item.text("content")))]))),
        other => Err(PageError::NotImplemented(format!("views area {other}"))),
    }
}

/// `StylePluginBase::render()` without grouping for the row-plugin styles:
/// `default` ([`unformatted`]) or `grid_responsive` ([`grid_responsive`]).
#[must_use]
pub fn row_set(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    match view.style.as_str() {
        "grid_responsive" => grid_responsive(view, rows),
        "grid" => grid(view, rows),
        "html_list" => html_list(view, rows),
        _ => unformatted(view, rows),
    }
}

/// `HtmlList::defineOptions()` over `StylePluginBase`'s: the options that
/// `$view->style_plugin->options` has when the view stores fewer.
fn html_list_options(view: &ViewExecutable) -> PhpArray {
    let mut options = arr(&[
        ("grouping", Value::Array(PhpArray::new())),
        ("row_class", Value::str("")),
        ("default_row_class", Value::Bool(true)),
        ("uses_fields", Value::Bool(false)),
        ("type", Value::str("ul")),
        ("wrapper_class", Value::str("item-list")),
        ("class", Value::str("")),
    ]);
    for (k, v) in view.style_options.iter() {
        options.insert(k.clone(), v.clone());
    }
    options
}

/// `StylePluginBase::render()` of the `html_list` style (`HtmlList`)
/// without grouping: one `views_view_list` set with the rendered rows. The
/// `#view` variables carry the `start` of an ordered list
/// (`getCurrentPage() * items_per_page + 1`, read by
/// [`preprocess_views_view_list`]).
#[must_use]
pub fn html_list(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    let mut vars = view_vars(view);
    let start = view.pager.current_page * view.pager.items_per_page + 1;
    vars.insert("list_start", Value::Int(i64::try_from(start).unwrap_or(1)));
    let set = arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_list")),
        ),
        ("#view", Value::Array(vars)),
        ("#options", Value::Array(html_list_options(view))),
        ("#rows", Value::Array(list)),
        ("#title", Value::str("")),
    ]);
    let mut out = PhpArray::new();
    out.push(Value::Array(set));
    out
}

/// Each word of a class option through `Html::cleanCssIdentifier()`.
fn clean_classes(classes: &str) -> Vec<String> {
    classes
        .split(' ')
        .map(|c| {
            rupal_component::html::clean_css_identifier(
                c,
                rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
            )
        })
        .collect()
}

/// `ViewsThemeHooks::preprocessViewsViewList()`: the list type and
/// attributes (`class`, `start` of an `ol`), the wrapper classes, then the
/// rows of [`preprocess_views_view_unformatted`].
pub fn preprocess_views_view_list(v: &mut PhpArray) {
    let options = php::arr(v, "options");
    let text = |k: &str| php::to_str(options.get(k).unwrap_or(&Value::Null));
    let mut list_attrs = PhpArray::new();
    let class = text("class");
    if !rupal_render::markup::php_empty(&Value::str(&class)) {
        let classes = clean_classes(&class);
        let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        list_attrs.insert("class", php::list(&refs));
    }
    let list_type = text("type");
    if list_type == "ol" {
        let view = php::arr(v, "view");
        let start = view.get("list_start").cloned().unwrap_or(Value::Int(1));
        list_attrs.insert("start", start);
    }
    let wrapper_class = text("wrapper_class");
    if !rupal_render::markup::php_empty(&Value::str(&wrapper_class)) {
        let classes = clean_classes(&wrapper_class);
        let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        let mut attrs = match v.get("attributes") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        attrs.insert("class", php::list(&refs));
        v.insert("attributes", Value::Array(attrs));
    }
    v.insert(
        "list",
        Value::Array(arr(&[
            ("attributes", attribute_value(list_attrs)),
            ("type", Value::str(&list_type)),
        ])),
    );
    preprocess_views_view_unformatted(v);
}

/// `GridResponsive::defineOptions()` over `StylePluginBase`'s: the options
/// that `$view->style_plugin->options` has when the view stores fewer.
fn grid_responsive_options(view: &ViewExecutable) -> PhpArray {
    let mut options = arr(&[
        // No `row_class`/`default_row_class`: the style uses no row class.
        ("grouping", Value::Array(PhpArray::new())),
        ("uses_fields", Value::Bool(false)),
        ("columns", Value::str("4")),
        ("cell_min_width", Value::str("100")),
        ("grid_gutter", Value::str("10")),
        ("alignment", Value::str("horizontal")),
    ]);
    for (k, v) in view.style_options.iter() {
        options.insert(k.clone(), v.clone());
    }
    options
}

/// `StylePluginBase::render()` of the `grid_responsive` style without
/// grouping: one `views_view_grid_responsive` set with the rendered rows.
#[must_use]
pub fn grid_responsive(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    let set = arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_grid_responsive")),
        ),
        ("#view", Value::Array(view_vars(view))),
        ("#options", Value::Array(grid_responsive_options(view))),
        ("#rows", Value::Array(list)),
        ("#title", Value::str("")),
    ]);
    let mut out = PhpArray::new();
    out.push(Value::Array(set));
    out
}

/// `ViewsThemeHooks::preprocessViewsViewGridResponsive()`: `items` with
/// the row content and its attributes (`getRowClass()` is empty: the style
/// does not use row classes).
pub fn preprocess_views_view_grid_responsive(v: &mut PhpArray) {
    let rows = php::arr(v, "rows");
    let mut items = PhpArray::new();
    for (k, row) in rows.iter() {
        items.insert(
            k.clone(),
            Value::Array(arr(&[
                ("content", row.clone()),
                ("attributes", attribute_value(PhpArray::new())),
            ])),
        );
    }
    v.insert("items", Value::Array(items));
}

/// `Grid::defineOptions()` over `StylePluginBase`'s.
fn grid_options(view: &ViewExecutable) -> PhpArray {
    let mut options = arr(&[
        ("grouping", Value::Array(PhpArray::new())),
        ("uses_fields", Value::Bool(false)),
        ("columns", Value::str("4")),
        ("automatic_width", Value::Bool(true)),
        ("alignment", Value::str("horizontal")),
        ("col_class_custom", Value::str("")),
        ("col_class_default", Value::Bool(true)),
        ("row_class_custom", Value::str("")),
        ("row_class_default", Value::Bool(true)),
    ]);
    for (k, v) in view.style_options.iter() {
        options.insert(k.clone(), v.clone());
    }
    options
}

/// `StylePluginBase::render()` of the `grid` style without grouping: one
/// `views_view_grid` set with the rendered rows.
#[must_use]
pub fn grid(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    let set = arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_grid")),
        ),
        ("#view", Value::Array(view_vars(view))),
        ("#options", Value::Array(grid_options(view))),
        ("#rows", Value::Array(list)),
        ("#title", Value::str("")),
    ]);
    let mut out = PhpArray::new();
    out.push(Value::Array(set));
    out
}

/// `Grid::getCustomClass()` without field tokens: each word of the custom
/// class through `Html::cleanCssIdentifier()`.
fn grid_custom_class(options: &PhpArray, kind: &str) -> Vec<String> {
    let class = php::to_str(
        options
            .get(format!("{kind}_class_custom").as_str())
            .unwrap_or(&Value::Null),
    );
    class
        .split(' ')
        .filter(|c| !c.is_empty())
        .map(|c| {
            rupal_component::html::clean_css_identifier(
                c,
                rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
            )
        })
        .collect()
}

/// The cells of a grid ([`preprocess_views_view_grid`]): `(row, column)`
/// of each result index for `count` results in `columns` columns
/// (`ViewsThemeHooks::preprocessViewsViewGrid()`: horizontal fills rows,
/// vertical fills columns, the first `count % columns` columns one row
/// longer).
#[must_use]
pub fn grid_positions(count: usize, columns: usize, horizontal: bool) -> Vec<(usize, usize)> {
    let columns = columns.max(1);
    let mut out = Vec::with_capacity(count);
    let (mut row, mut col) = (0, 0);
    let mut remainders = count % columns;
    let num_rows = count / columns;
    for _ in 0..count {
        out.push((row, col));
        if horizontal {
            if col + 1 >= columns {
                col = 0;
                row += 1;
            } else {
                col += 1;
            }
        } else {
            row += 1;
            if remainders == 0 && row == num_rows {
                row = 0;
                col += 1;
            } else if remainders > 0 && row == num_rows + 1 {
                row = 0;
                col += 1;
                remainders -= 1;
            }
        }
    }
    out
}

/// `ViewsThemeHooks::preprocessViewsViewGrid()`: `items`, the rows (or the
/// columns of a vertical grid) of cells with their attributes (custom
/// classes, the automatic width).
pub fn preprocess_views_view_grid(v: &mut PhpArray) {
    let options = php::arr(v, "options");
    let horizontal = php::to_str(options.get("alignment").unwrap_or(&Value::Null)) != "vertical";
    let columns = usize::try_from(rupal_typed_data::php::to_int(
        options.get("columns").unwrap_or(&Value::Null),
    ))
    .unwrap_or(1)
    .max(1);
    let rows: Vec<Value> = php::arr(v, "rows").iter().map(|(_, r)| r.clone()).collect();
    let positions = grid_positions(rows.len(), columns, horizontal);
    let automatic_width = options
        .get("automatic_width")
        .is_none_or(rupal_typed_data::php::to_bool);
    let width = format!("width: {}%;", php_float(100.0 / columns as f64));
    let attributes = |kind: &str, with_width: bool| {
        let mut a = arr(&[(
            "class",
            php::list(
                &grid_custom_class(&options, kind)
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            ),
        )]);
        if with_width && automatic_width {
            a.insert("style", Value::str(&width));
        }
        attribute_value(a)
    };
    // outer[i] = (attributes, cells): rows of a horizontal grid, columns
    // of a vertical one.
    let mut outer: Vec<(Value, Vec<(Value, Value)>)> = Vec::new();
    for (item, (row, col)) in rows.into_iter().zip(positions) {
        let (o, inner) = if horizontal { (row, col) } else { (col, row) };
        while outer.len() <= o {
            outer.push((
                attributes(if horizontal { "row" } else { "col" }, !horizontal),
                Vec::new(),
            ));
        }
        let cell_attributes = attributes(if horizontal { "col" } else { "row" }, horizontal);
        let cells = &mut outer[o].1;
        while cells.len() < inner {
            cells.push((attribute_value(PhpArray::new()), Value::str("")));
        }
        cells.push((cell_attributes, item));
    }
    let mut items = PhpArray::new();
    for (attrs, cells) in outer {
        let mut content = PhpArray::new();
        for (a, c) in cells {
            content.push(Value::Array(arr(&[("content", c), ("attributes", a)])));
        }
        items.push(Value::Array(arr(&[
            ("content", Value::Array(content)),
            ("attributes", attrs),
        ])));
    }
    v.insert("items", Value::Array(items));
    v.insert("horizontal", Value::Bool(horizontal));
}

/// PHP's float to string for the grid width (`25`, `33.333333333333`).
fn php_float(f: f64) -> String {
    php::to_str(&Value::Float(f))
}

/// The summary style of an argument summary (`default_summary`,
/// `unformatted_summary`): one set with the summary rows
/// (`link`: a link element, `count`, `separator`).
#[must_use]
pub fn summary_set(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    let hook = if view.style == "unformatted_summary" {
        "views_view_summary_unformatted"
    } else {
        "views_view_summary"
    };
    let mut options = arr(&[
        ("base_path", Value::str("")),
        ("count", Value::Bool(true)),
        ("override", Value::Bool(false)),
        ("items_per_page", Value::Int(25)),
    ]);
    if view.style == "unformatted_summary" {
        options.insert("inline", Value::Bool(false));
        options.insert("separator", Value::str(""));
    }
    for (k, v) in view.style_options.iter() {
        options.insert(k.clone(), v.clone());
    }
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    arr(&[
        ("#theme", php::list(&view.build_theme_functions(hook))),
        ("#view", Value::Array(view_vars(view))),
        ("#options", Value::Array(options)),
        ("#rows", Value::Array(list)),
        ("#title", Value::str("")),
    ])
}

/// `StylePluginBase::render()` of the `default` style without grouping:
/// one `views_view_unformatted` set with the rendered rows.
#[must_use]
pub fn unformatted(view: &ViewExecutable, rows: Vec<PhpArray>) -> PhpArray {
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    let set = arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_unformatted")),
        ),
        ("#view", Value::Array(view_vars(view))),
        ("#options", Value::Array(view.style_options.clone())),
        ("#rows", Value::Array(list)),
        ("#title", Value::str("")),
    ]);
    let mut out = PhpArray::new();
    out.push(Value::Array(set));
    out
}

/// `ViewsThemeHooks::preprocessViewsViewUnformatted()` (`row_class` is
/// empty in the core views, `getRowClass()` adds nothing).
pub fn preprocess_views_view_unformatted(v: &mut PhpArray) {
    let options = php::arr(v, "options");
    // StylePluginBase::defineOptions(): `default_row_class` is TRUE when
    // the view stores no style options (a wizard view).
    v.insert(
        "default_row_class",
        Value::Bool(
            options
                .get("default_row_class")
                .is_none_or(rupal_typed_data::php::to_bool),
        ),
    );
    // getRowClass(): the `row_class` option, each word through
    // Html::cleanCssIdentifier(), added as one class string (tokens of
    // fields are not ported: the core row classes have none).
    let row_class = php::to_str(options.get("row_class").unwrap_or(&Value::Null));
    let row_class = row_class
        .split(' ')
        .map(|c| {
            rupal_component::html::clean_css_identifier(
                c,
                rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let rows = php::arr(v, "rows");
    let mut out = PhpArray::new();
    for (k, row) in rows.iter() {
        let mut attrs = PhpArray::new();
        if !row_class.is_empty() {
            attrs.insert("class", php::list(&[row_class.as_str()]));
        }
        out.insert(
            k.clone(),
            Value::Array(arr(&[
                ("content", row.clone()),
                ("attributes", attribute_value(attrs)),
            ])),
        );
    }
    v.insert("rows", Value::Array(out));
}

// ---------------------------------------------------------------------------
// The `entity` area: a taxonomy term (stand-in for the taxonomy module's
// `TermViewBuilder`).
// ---------------------------------------------------------------------------

/// A loaded taxonomy term with the field definitions of its vocabulary.
#[derive(Debug)]
pub struct Term {
    /// The term.
    pub entity: ContentEntity,
    /// The field definitions of its vocabulary.
    pub fields: Vec<rupal_field::definitions::FieldDefinition>,
    /// The files that its formatted text (the description) references by
    /// `data-entity-uuid` (`editor_file_reference`): uuid => (fid, URI), or
    /// `None` when no file has the UUID.
    pub editor_files: std::collections::HashMap<String, Option<(i64, String)>>,
}

impl Term {
    /// A loaded term with the files its formatted text references.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn new(
        conn: &Connection,
        entity: ContentEntity,
        fields: Vec<rupal_field::definitions::FieldDefinition>,
    ) -> Result<Self, PageError> {
        let uuids = rupal_module_node::view::editor_file_uuids(&entity, &fields);
        let editor_files = rupal_module_node::view::fetch_editor_files(conn, &uuids).await?;
        Ok(Self {
            entity,
            fields,
            editor_files,
        })
    }

    /// `id()`.
    #[must_use]
    pub fn id(&self) -> i64 {
        self.entity.id().unwrap_or(0)
    }

    /// `label()`.
    #[must_use]
    pub fn label(&self) -> String {
        text_of(&self.entity, "name", "value")
    }

    /// `isPublished()`.
    #[must_use]
    pub fn published(&self) -> bool {
        text_of(&self.entity, "status", "value") == "1"
    }
}

/// Loads term `tid`. `None` when it does not exist.
///
/// # Errors
///
/// Database and config errors.
pub async fn load_term(
    conn: &Connection,
    ctx: &PageContext,
    tid: i64,
) -> Result<Option<Term>, PageError> {
    load_term_with(conn, ctx, tid, None).await
}

/// Loads revision `vid` of a term (`loadRevision()`: the revision page of
/// `EntityRevisionViewController`). `None` when it does not exist.
///
/// # Errors
///
/// Database and config errors.
pub async fn load_term_revision(
    conn: &Connection,
    ctx: &PageContext,
    vid: i64,
) -> Result<Option<Term>, PageError> {
    load_term_with(conn, ctx, 0, Some(vid)).await
}

async fn load_term_with(
    conn: &Connection,
    ctx: &PageContext,
    tid: i64,
    revision: Option<i64>,
) -> Result<Option<Term>, PageError> {
    let t = rupal_entity::entity_type::entity_type("taxonomy_term")
        .ok_or_else(|| setup("no taxonomy_term entity type"))?;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(setup)?;
    let loaded = match revision {
        Some(vid) => storage.load_revision_entity(vid).await,
        None => storage.load_entity(tid).await,
    };
    let Some(entity) = loaded.map_err(setup)? else {
        return Ok(None);
    };
    let set = FieldConfigSet::from_config(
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
    .map_err(setup)?;
    let fields = field_definitions("taxonomy_term", &entity.bundle(), &set).map_err(setup)?;
    Ok(Some(Term::new(conn, entity, fields).await?))
}

/// The base field display options of terms (`Term::baseFieldDefinitions()`).
fn term_display_options(name: &str) -> Option<PhpArray> {
    let (formatter, weight) = match name {
        "name" => ("string", -5),
        "description" => ("text_default", 0),
        _ => return None,
    };
    Some(arr(&[
        ("label", Value::str("hidden")),
        ("type", Value::str(formatter)),
        ("weight", Value::Int(weight)),
    ]))
}

/// The term object in render arrays (`#taxonomy_term`).
fn term_object(term: &Term) -> Value {
    let tid = term.id();
    let bundle = term.entity.bundle();
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&tid.to_string()));
    methods.insert("label", Value::str(&term.label()));
    methods.insert("getName", Value::str(&term.label()));
    methods.insert("bundle", Value::str(&bundle));
    methods.insert("getEntityTypeId", Value::str("taxonomy_term"));
    methods.insert("isNew", Value::Bool(false));
    methods.insert("isPublished", Value::Bool(term.published()));
    let mut props = PhpArray::new();
    props.insert(TWIG_METHODS, Value::Array(methods));
    props.insert("tid", Value::Int(tid));
    props.insert("vid", Value::str(&bundle));
    props.insert("url", Value::str(&format!("/taxonomy/term/{tid}")));
    Value::Object(PhpObject {
        class: ClassName::new(TERM_CLASS),
        props,
    })
}

/// The formatter environment of a term's view: the files of its formatted
/// text (`EditorFileReference::process()`; no referenced entities.
#[derive(Debug)]
struct TermEnvironment<'a> {
    ctx: &'a PageContext,
    term: &'a Term,
}

impl FormatterEnvironment for TermEnvironment<'_> {
    fn referenced_entity(
        &self,
        _: &str,
        _: &str,
    ) -> Option<rupal_field::formatter::ReferencedEntity> {
        None
    }

    fn editor_file(&self, uuid: &str) -> Option<Option<rupal_field::formatter::EditorFileFacts>> {
        rupal_module_node::view::editor_file_facts(
            self.ctx,
            self.term.editor_files.get(uuid)?.as_ref(),
        )
    }
}

/// `TermViewBuilder::view($term, $view_mode)` with its built components.
///
/// # Errors
///
/// Unported formatters.
pub fn term_view(ctx: &PageContext, term: &Term, view_mode: &str) -> Result<PhpArray, PageError> {
    let tid = term.id();
    let bundle = term.entity.bundle();
    let langcode = term.entity.langcode();
    let object = term_object(term);
    let defaults: Vec<FieldDisplayDefault> = term
        .fields
        .iter()
        .map(|f| FieldDisplayDefault {
            name: f.name.clone(),
            configurable: true,
            options: term_display_options(&f.name).unwrap_or_default(),
        })
        .collect();
    let display = collect_render_display(
        |name| ctx.config.get(name),
        "taxonomy_term",
        &bundle,
        view_mode,
        &defaults,
        &[],
    );
    // getBuildDefaults() + layout_builder's build defaults alter.
    let mut contexts = PhpArray::new();
    if ctx.module_exists("layout_builder") {
        contexts.push(Value::str("route.name.is_layout_builder_ui"));
    }
    let tid_s = tid.to_string();
    let cache = arr(&[
        (
            "tags",
            php::list(&["taxonomy_term_view", &format!("taxonomy_term:{tid}")]),
        ),
        ("contexts", Value::Array(contexts)),
        ("max-age", Value::Int(-1)),
        (
            "keys",
            php::list(&["entity_view", "taxonomy_term", &tid_s, view_mode]),
        ),
        ("bin", Value::str("render")),
    ]);
    // EntityViewBuilder::addContextualLinks(): the `taxonomy_term` group
    // with the term and its `changed` time.
    let contextual = arr(&[(
        "taxonomy_term",
        Value::Array(arr(&[
            (
                "route_parameters",
                Value::Array(arr(&[("taxonomy_term", Value::Int(tid))])),
            ),
            (
                "metadata",
                Value::Array(arr(&[(
                    "changed",
                    Value::str(&text_of(&term.entity, "changed", "value")),
                )])),
            ),
        ])),
    )]);
    // getBuildDefaults(): render cache keys only for the default revision.
    let mut cache = cache;
    if !term.entity.is_default_revision() {
        cache.remove("keys");
        cache.remove("bin");
    }
    let mut build = arr(&[
        ("#taxonomy_term", object.clone()),
        ("#view_mode", Value::str(view_mode)),
        ("#cache", Value::Array(cache)),
        ("#theme", Value::str("taxonomy_term")),
        ("#contextual_links", Value::Array(contextual)),
    ]);
    let env = TermEnvironment { ctx, term };
    for c in &display.components {
        let Some(def) = term.fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        if c.formatter.is_none() {
            continue;
        }
        let items: Vec<PhpArray> = term
            .entity
            .get(&c.name)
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
            .collect();
        let info = FieldViewInfo {
            label: def.label.as_deref().unwrap_or_default(),
            field_type: &def.field_type,
            translatable: def.translatable,
            multiple: def.storage.cardinality != 1,
            entity_type: "taxonomy_term",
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
            env: &env,
        };
        let mut element = field_view(c, &info, fctx, &items)
            .map_err(|e| PageError::NotImplemented(e.to_string()))?;
        if !element.is_empty() {
            element.insert("#weight", c.weight.clone());
        }
        build.insert(c.name.as_str(), Value::Array(element));
    }
    Ok(build)
}

/// `TaxonomyThemeHooks::preprocessTaxonomyTerm()`.
pub fn preprocess_taxonomy_term(v: &mut PhpArray, ctx: &PageContext) {
    let mut elements = php::arr(v, "elements");
    let view_mode = elements.get("#view_mode").cloned().unwrap_or(Value::Null);
    let term = elements
        .get("#taxonomy_term")
        .cloned()
        .unwrap_or(Value::Null);
    let tid = match &term {
        Value::Object(o) => match o.prop("tid") {
            Some(Value::Int(i)) => *i,
            _ => 0,
        },
        _ => 0,
    };
    v.insert("view_mode", view_mode.clone());
    v.insert("term", term);
    v.insert("url", Value::str(&format!("/taxonomy/term/{tid}")));
    v.insert("name", elements.get("name").cloned().unwrap_or(Value::Null));
    elements.remove("name");
    let page = php::to_str(&view_mode) == "full"
        && ctx.request.route == "entity.taxonomy_term.canonical"
        && ctx.request.raw_parameter("taxonomy_term") == Some(tid.to_string().as_str());
    v.insert("page", Value::Bool(page));
    let mut content = PhpArray::new();
    for k in php::children(&elements, false) {
        if let Some(c) = elements.get(k.clone()) {
            content.insert(k, c.clone());
        }
    }
    v.insert("content", Value::Array(content));
    v.insert("elements", Value::Array(elements));
}

// ---------------------------------------------------------------------------
// Feed displays.
// ---------------------------------------------------------------------------

/// The absolute URL of a path display of the view (`$view->getUrl()` with
/// the arguments, `absolute`).
fn display_url(ctx: &PageContext, path: &str, args: &[String]) -> String {
    let mut i = 0;
    let parts: Vec<String> = path
        .split('/')
        .map(|p| {
            if p == "%" || p.starts_with('%') {
                let a = args.get(i).cloned().unwrap_or_default();
                i += 1;
                a
            } else {
                p.to_owned()
            }
        })
        .collect();
    format!("{}/{}", site_url(ctx), parts.join("/"))
}

/// `$base_url` of the request (`http://<host>`).
#[must_use]
pub fn site_url(ctx: &PageContext) -> String {
    let host = if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    };
    format!("http://{host}")
}

/// `Feed::attachTo()` + `Rss::attachTo()` of the enabled feed displays
/// attached to `display_id`: the feed icons (`#theme feed_icon`) and the
/// `html_head_link` items (`rel alternate`).
#[must_use]
pub fn feed_attachments(
    ctx: &PageContext,
    view: &ViewExecutable,
    title: &str,
) -> (Vec<PhpArray>, Vec<PhpArray>) {
    let mut icons = Vec::new();
    let mut links = Vec::new();
    for id in view.config.display_ids() {
        let Some(d) = view.config.display(id) else {
            continue;
        };
        if d.plugin() != "feed" || !d.is_enabled() {
            continue;
        }
        let attached = match d.option("displays") {
            Some(Value::Array(a)) => a
                .get(view.display_id.as_str())
                .is_some_and(rupal_typed_data::php::to_bool),
            _ => false,
        };
        if !attached {
            continue;
        }
        let Some(path) = d.option("path").and_then(rupal_typed_data::php::to_string) else {
            continue;
        };
        let url = display_url(ctx, &path, &view.ctx.args);
        icons.push(arr(&[
            ("#theme", Value::str("feed_icon")),
            ("#url", Value::str(&url)),
            ("#title", Value::str(title)),
        ]));
        links.push(arr(&[
            ("rel", Value::str("alternate")),
            ("type", Value::str("application/rss+xml")),
            ("title", Value::str(title)),
            ("href", Value::str(&url)),
        ]));
    }
    (icons, links)
}

/// `EntityTranslationRenderTrait::getEntityTranslationRenderer()`: the
/// language of the entity rows from the row option `rendering_language`.
/// `None` for the default translation (`***LANGUAGE_entity_default***`) and
/// for `***LANGUAGE_entity_translation***` (the row's own language,
/// [`crate::executable::ResultRow::langcode`]).
#[must_use]
pub fn rendering_langcode(ctx: &PageContext, rendering_language: Option<&str>) -> Option<String> {
    match rendering_language {
        None | Some("" | "***LANGUAGE_entity_default***" | "***LANGUAGE_entity_translation***") => {
            None
        }
        Some("***LANGUAGE_language_content***") => Some(ctx.request.language.content.clone()),
        Some("***LANGUAGE_language_interface***") => Some(ctx.request.language.interface.clone()),
        Some(langcode) => Some(langcode.to_owned()),
    }
}

// ---------------------------------------------------------------------------
// The `rss` style and the `node_rss` row.
// ---------------------------------------------------------------------------

/// `Rss::render()` of the node row plugin: one `views_view_row_rss`
/// element per row.
///
/// # Errors
///
/// Database errors and unported formatters.
pub async fn node_rss_rows(
    ctx: &PageContext,
    conn: &Connection,
    view: &ViewExecutable,
    ids: &[i64],
    view_mode: &str,
) -> Result<Vec<PhpArray>, PageError> {
    let base = site_url(ctx);
    let mut out = Vec::with_capacity(ids.len());
    for nid in ids {
        let Some(page) = rupal_module_node::view::load(conn, &ctx.config, *nid).await? else {
            continue;
        };
        let mut build = rupal_module_node::view::view(ctx, &page, view_mode)?;
        // `$build['#cache']['keys'][] = 'view_rss'; unset($build['#theme']);`
        if let Some(Value::Array(cache)) = build.get_mut("#cache")
            && let Some(Value::Array(keys)) = cache.get_mut("keys")
        {
            keys.push(Value::str("view_rss"));
        }
        build.remove("#theme");
        let node = &page.node;
        let created = text_of(node, "created", "value")
            .parse::<i64>()
            .unwrap_or(0);
        let owner = text_of(node, "uid", "target_id");
        let creator = page
            .users
            .get(&owner)
            .map(|u| u.name.clone())
            .unwrap_or_default();
        let elements = vec![
            arr(&[
                ("key", Value::str("pubDate")),
                ("value", Value::str(&gmdate_r(created))),
            ]),
            arr(&[
                ("key", Value::str("dc:creator")),
                ("value", Value::str(&creator)),
            ]),
            arr(&[
                ("key", Value::str("guid")),
                ("value", Value::str(&format!("{nid} at {base}"))),
                (
                    "attributes",
                    Value::Array(arr(&[("isPermaLink", Value::str("false"))])),
                ),
            ]),
        ];
        let mut elements = elements;
        // CommentHooks::entityView() in the `rss` view mode (when the
        // display shows `links`): a `comments` element for each comment
        // field that is not hidden (an article without a stored value
        // counts: its status is NULL).
        if ctx.module_exists("comment") && rss_display_shows_links(ctx, &node.bundle(), view_mode) {
            for f in page.fields.iter().filter(|f| f.field_type == "comment") {
                if text_of(node, &f.name, "status") != "0" {
                    elements.push(arr(&[
                        ("key", Value::str("comments")),
                        ("value", Value::str(&format!("{base}/node/{nid}#comments"))),
                    ]));
                }
            }
        }
        let mut elements_list = PhpArray::new();
        for e in elements {
            elements_list.push(Value::Array(e));
        }
        let mut row = arr(&[
            ("title", Value::str(&text_of(node, "title", "value"))),
            ("link", Value::str(&format!("{base}/node/{nid}"))),
            ("elements", Value::Array(elements_list)),
            ("nid", Value::str(&nid.to_string())),
        ]);
        if view_mode != "title" {
            // preprocessViewsViewRowRss() renders the description to a
            // string that Twig escapes: the escape runs as a `#post_render`
            // of a wrapper (Rupal renders render arrays when Twig prints
            // them).
            row.insert(
                "description",
                Value::Array(arr(&[
                    ("#post_render", php::list(&[ESCAPE_POST_RENDER])),
                    ("content", Value::Array(build)),
                ])),
            );
        }
        out.push(arr(&[
            (
                "#theme",
                php::list(&view.build_theme_functions("views_view_row_rss")),
            ),
            ("#view", Value::Array(view_vars(view))),
            ("#row", Value::Array(row)),
        ]));
    }
    Ok(out)
}

/// `RssFields::render()` of node rows: each item's title,
/// description, creator, date and GUID are the outputs of the fields the
/// row options name (escaped in the feed like PHP's rendered field
/// markup); the link (and a permalink GUID) is the absolute URL of the
/// row's node, which the link field must print as a URL (`entity_link`
/// with `output_url_as_text`; aliases are not applied).
///
/// # Errors
///
/// [`PageError::NotImplemented`] for another link field.
pub fn rss_fields_rows(
    ctx: &PageContext,
    view: &ViewExecutable,
    options: &PhpArray,
    rows: &[(crate::render::NodeRow, Vec<(String, PhpArray)>)],
) -> Result<Vec<PhpArray>, PageError> {
    let base = site_url(ctx);
    let opt = |k: &str| php::to_str(options.get(k).unwrap_or(&Value::Null));
    let link_field = opt("link_field");
    let link_ok = view.fields.iter().any(|f| {
        f.item.id == link_field
            && f.plugin == crate::handlers::FieldPlugin::EntityLink
            && f.item
                .options
                .get("output_url_as_text")
                .is_some_and(rupal_typed_data::php::to_bool)
    });
    if !link_ok {
        return Err(PageError::NotImplemented(format!(
            "views rss_fields link field {link_field}"
        )));
    }
    let guid = php::arr(options, "guid_field_options");
    let guid_field = php::to_str(guid.get("guid_field").unwrap_or(&Value::Null));
    let permalink = guid
        .get("guid_field_is_permalink")
        .is_some_and(rupal_typed_data::php::to_bool);
    let mut out = Vec::with_capacity(rows.len());
    for (node, fields) in rows {
        let value = |id: &str, callback: &str| -> Value {
            match fields.iter().find(|(k, _)| k == id) {
                Some((_, el)) => Value::Array(arr(&[
                    ("#post_render", php::list(&[callback])),
                    ("content", Value::Array(el.clone())),
                ])),
                None => Value::str(""),
            }
        };
        let field = |id: &str| value(id, RSS_FIELD_RAW_POST_RENDER);
        let link = format!("{base}/node/{}", node.nid);
        let mut elements = PhpArray::new();
        for (key, id) in [
            ("pubDate", opt("date_field")),
            ("dc:creator", opt("creator_field")),
        ] {
            elements.push(Value::Array(arr(&[
                ("key", Value::str(key)),
                ("value", field(&id)),
            ])));
        }
        let guid_element = if permalink && guid_field == link_field {
            arr(&[
                ("key", Value::str("guid")),
                ("value", Value::str(&link)),
                (
                    "attributes",
                    Value::Array(arr(&[("isPermaLink", Value::str("true"))])),
                ),
            ])
        } else {
            arr(&[
                ("key", Value::str("guid")),
                ("value", field(&guid_field)),
                (
                    "attributes",
                    Value::Array(arr(&[("isPermaLink", Value::str("false"))])),
                ),
            ])
        };
        elements.push(Value::Array(guid_element));
        let row = arr(&[
            ("title", field(&opt("title_field"))),
            ("link", Value::str(&link)),
            (
                "description",
                value(&opt("description_field"), RSS_FIELD_POST_RENDER),
            ),
            ("elements", Value::Array(elements)),
        ]);
        out.push(arr(&[
            (
                "#theme",
                php::list(&view.build_theme_functions("views_view_row_rss")),
            ),
            ("#view", Value::Array(view_vars(view))),
            ("#row", Value::Array(row)),
        ]));
    }
    Ok(out)
}

/// `$display->getComponent('links')` of the node's display in a view mode
/// (the `default` display when the mode's display is missing or off).
fn rss_display_shows_links(ctx: &PageContext, bundle: &str, view_mode: &str) -> bool {
    let display = |mode: &str| {
        ctx.config
            .get(&format!("core.entity_view_display.node.{bundle}.{mode}"))
            .filter(|d| d.get("status").is_none_or(rupal_typed_data::php::to_bool))
    };
    let Some(d) = display(view_mode).or_else(|| display("default")) else {
        return false;
    };
    matches!(d.get("content"), Some(Value::Array(c)) if c.contains_key("links"))
}

/// PHP `gmdate('r', $timestamp)`: `Wed, 02 Dec 2026 05:30:32 +0000`.
#[must_use]
pub fn gmdate_r(timestamp: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = timestamp.div_euclid(86_400);
    let secs = timestamp.rem_euclid(86_400);
    let weekday = DAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)];
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let month = MONTHS[usize::try_from(m - 1).unwrap_or(0)];
    format!(
        "{weekday}, {d:02} {month} {y} {:02}:{:02}:{:02} +0000",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// `Rss::render()` of the `rss` style: the `views_view_rss` element with
/// the rows, the channel title and description.
#[must_use]
pub fn rss_element(
    view: &ViewExecutable,
    rows: Vec<PhpArray>,
    title: &str,
    link: &str,
) -> PhpArray {
    let mut list = PhpArray::new();
    for r in rows {
        list.push(Value::Array(r));
    }
    // preprocessViewsViewRss(): the description without tags and entities.
    let description = rupal_component::html::decode_entities(&strip_tags(
        &view
            .style_options
            .get("description")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default(),
    ));
    let vars = arr(&[
        ("title", Value::str(title)),
        ("link", Value::str(link)),
        ("description", Value::str(&description)),
    ]);
    arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_rss")),
        ),
        ("#view", Value::Array(vars)),
        ("#options", Value::Array(view.style_options.clone())),
        ("#rows", Value::Array(list)),
    ])
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match (in_tag, c) {
            (false, '<') => in_tag = true,
            (true, '>') => in_tag = false,
            (false, c) => out.push(c),
            (true, _) => {}
        }
    }
    out
}

/// `ViewsThemeHooks::preprocessViewsViewRss()`.
pub fn preprocess_views_view_rss(v: &mut PhpArray) {
    let vars = php::arr(v, "view");
    for k in ["title", "link", "description"] {
        v.insert(k, vars.get(k).cloned().unwrap_or(Value::str("")));
    }
    v.insert("langcode", Value::str("en"));
    // `new Attribute($style->namespaces)`.
    v.insert(
        "namespaces",
        attribute_value(arr(&[(
            "xmlns:dc",
            Value::str("http://purl.org/dc/elements/1.1/"),
        )])),
    );
    let rows = v
        .get("rows")
        .cloned()
        .unwrap_or(Value::Array(PhpArray::new()));
    v.insert("items", rows);
    v.insert("channel_elements", Value::Array(PhpArray::new()));
}

/// `ViewsThemeHooks::preprocessViewsViewRowRss()`: the description is
/// rendered by the renderer ([`render_rss_descriptions`]) before the
/// template runs, so here it is already a string.
pub fn preprocess_views_view_row_rss(v: &mut PhpArray) {
    let row = php::arr(v, "row");
    v.insert("title", row.get("title").cloned().unwrap_or(Value::Null));
    v.insert("link", row.get("link").cloned().unwrap_or(Value::Null));
    v.insert(
        "description",
        row.get("description").cloned().unwrap_or(Value::str("")),
    );
    let mut items = PhpArray::new();
    if let Some(Value::Array(elements)) = row.get("elements") {
        for (k, e) in elements.iter() {
            let Value::Array(e) = e else { continue };
            let mut item = e.clone();
            let attrs = php::arr(e, "attributes");
            item.insert("attributes", attribute_value(attrs));
            items.insert(k.clone(), Value::Array(item));
        }
    }
    v.insert("item_elements", Value::Array(items));
}

/// `ViewsThemeHooks::preprocessViewsMiniPager()`: previous and next links
/// to `<current>` with the updated pager query.
fn preprocess_views_mini_pager(
    v: &mut PhpArray,
    ctx: &PageContext,
    pctx: &rupal_theme::PreprocessContext<'_>,
) {
    if v.get("pagination_heading_level")
        .is_none_or(rupal_render::markup::php_empty)
    {
        v.insert("pagination_heading_level", Value::str("h4"));
    }
    let element = v
        .get("element")
        .map(rupal_typed_data::php::to_int)
        .and_then(|e| usize::try_from(e).ok())
        .unwrap_or(0);
    let parameters = php::arr(v, "parameters").clone();
    let tags = php::arr(v, "tags").clone();
    let Some(pager) = ctx.pager.get_pager(element) else {
        return;
    };
    let current = pager.current_page;
    let total = pager.total_pages;
    let link = |page: u64, tag: i64| {
        let mut options = PhpArray::new();
        options.insert(
            "query",
            Value::Array(ctx.pager.updated_parameters(&parameters, element, page)),
        );
        let url = rupal_routing::Url::from_route("<current>", PhpArray::new(), options);
        let mut l = PhpArray::new();
        l.insert("href", Value::str(&(pctx.url)(&url).unwrap_or_default()));
        if let Some(t) = tags.get(tag) {
            l.insert("text", t.clone());
        }
        l.insert("attributes", attribute_value(PhpArray::new()));
        Value::Array(l)
    };
    let mut items = PhpArray::new();
    items.insert(
        "current",
        Value::Int(i64::try_from(current + 1).unwrap_or(0)),
    );
    if total > 1 && current > 0 {
        items.insert("previous", link(current - 1, 1));
    }
    if current + 1 < total {
        items.insert("next", link(current + 1, 3));
    }
    v.insert("items", Value::Array(items));
    v.insert(
        "heading_id",
        Value::str(&pctx.unique_id("pagination-heading")),
    );
}

/// Registers the callbacks of this module part.
pub fn register(args: &mut rupal_page::hooks::RenderSetupArgs<'_>) {
    args.callbacks
        .post_render(RSS_FIELD_RAW_POST_RENDER, |s, _| Ok(s.trim().to_owned()));
    args.callbacks.post_render(RSS_FIELD_POST_RENDER, |s, _| {
        Ok(rupal_component::html::escape(s.trim()))
    });
    args.callbacks.post_render(ESCAPE_POST_RENDER, |s, _| {
        Ok(rupal_component::html::escape(&s))
    });
    // FieldPluginBase::renderText() and EntityLink's URL as text: the page's path validator and URLs.
    for (name, url_text) in [
        (crate::render_text::POST_RENDER, false),
        (crate::render_text::URL_TEXT_POST_RENDER, true),
    ] {
        let ctx = std::sync::Arc::clone(args.ctx);
        let routes = std::sync::Arc::clone(args.routes);
        let urls = std::sync::Arc::clone(&args.urls);
        args.callbacks.post_render(name, move |_, el| {
            let validator = rupal_page::path_validator::PagePathValidator::new(&ctx, &routes);
            let generate = |u: &rupal_routing::Url| urls(u);
            let env = crate::render_text::LinkEnv {
                validator: &validator,
                protocols: validator.protocols(),
                generate: &generate,
                base_path: "/",
            };
            Ok(if url_text {
                crate::render_text::url_text_post_render(el, &env)
            } else {
                crate::render_text::post_render(el, &env)
            })
        });
    }
    args.callbacks.post_render(XSS_ADMIN_POST_RENDER, |s, _| {
        Ok(rupal_component::xss::filter_admin(
            &s,
            &rupal_routing::default_filter_protocols(),
        ))
    });
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewFields",
        |v, _| preprocess_views_view_fields(v),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewUnformatted",
        |v, _| preprocess_views_view_unformatted(v),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGridResponsive",
        |v, _| preprocess_views_view_grid_responsive(v),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewList",
        |v, _| preprocess_views_view_list(v),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGrid",
        |v, _| preprocess_views_view_grid(v),
    );
    // The summary rows are prepared by the controller (`summary_set()`).
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewSummary",
        |_, _| {},
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewSummaryUnformatted",
        |_, _| {},
    );
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    args.preprocess.register(
        "Drupal\\taxonomy\\Hook\\TaxonomyThemeHooks:preprocessTaxonomyTerm",
        move |v, _| preprocess_taxonomy_term(v, &ctx),
    );
    let pager_ctx: Arc<PageContext> = Arc::clone(args.ctx);
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsMiniPager",
        move |v, pctx| preprocess_views_mini_pager(v, &pager_ctx, pctx),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewRss",
        |v, _| preprocess_views_view_rss(v),
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewRowRss",
        |v, _| preprocess_views_view_row_rss(v),
    );
}

/// `Time::getLifespan('output')`: `output_lifespan`, or
/// `output_lifespan_custom` when it is `custom` (the defaults: 3600).
#[must_use]
pub fn time_cache_lifespan(options: &PhpArray) -> i64 {
    let get = |k: &str| options.get(k).and_then(rupal_typed_data::php::to_string);
    match get("output_lifespan").as_deref() {
        Some("custom") => get("output_lifespan_custom")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        Some(v) => v.parse().unwrap_or(0),
        None => 3600,
    }
}

// ---------------------------------------------------------------------------
// The `fields` row in the `default` style.
// ---------------------------------------------------------------------------

/// The text of a field handler option (`''` when unset).
fn opt_text(options: &PhpArray, key: &str) -> String {
    options
        .get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// A field handler option that defaults to TRUE (`element_default_classes`).
fn opt_default_true(options: &PhpArray, key: &str) -> bool {
    options.get(key).is_none_or(rupal_typed_data::php::to_bool)
}

/// `Fields::render()` with `ViewsThemeHooks::preprocessViewsViewFields()`:
/// one `views_view_fields` element per result row. The field variables are
/// computed here (the template layer has no `$view`) and moved into place
/// by the preprocess callback. Row options: the `fields` row defaults
/// (`default_field_elements`, no inline fields, no separator).
#[must_use]
pub fn fields_rows(
    view: &ViewExecutable,
    outputs: &[(crate::render::NodeRow, Vec<(String, PhpArray)>)],
) -> Vec<PhpArray> {
    let class = |v: &str| {
        rupal_component::html::clean_css_identifier(
            v,
            rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
        )
    };
    let mut out = Vec::new();
    for (_, row_outputs) in outputs {
        let mut fields = PhpArray::new();
        for (id, content) in row_outputs {
            let Some(handler) = view.fields.iter().find(|f| f.item.id == *id) else {
                continue;
            };
            let o = &handler.item.options;
            if o.get("exclude").is_some_and(rupal_typed_data::php::to_bool) {
                continue;
            }
            let default_classes = opt_default_true(o, "element_default_classes");
            let field_class = class(id);
            let mut object = PhpArray::new();
            // elementType(TRUE, FALSE, FALSE).
            let element_type = match opt_text(o, "element_type").as_str() {
                "0" => String::new(),
                "" => "span".to_owned(),
                t => t.to_owned(),
            };
            object.insert("inline", Value::Bool(false));
            object.insert("has_label_colon", Value::Bool(false));
            object.insert("element_type", Value::str(&element_type));
            if !element_type.is_empty() {
                let mut classes = Vec::new();
                if default_classes {
                    classes.push("field-content".to_owned());
                }
                let extra = opt_text(o, "element_class");
                if !extra.is_empty() {
                    classes.push(extra);
                }
                let mut a = PhpArray::new();
                if !classes.is_empty() {
                    a.insert("class", php::list(&classes));
                }
                object.insert("element_attributes", attribute_value(a));
            }
            object.insert("content", Value::Array(content.clone()));
            object.insert("raw", Value::Null);
            object.insert("class", Value::str(&field_class));
            // elementWrapperType(TRUE, TRUE), then `div` for the default
            // field elements.
            // `'0'` is "none" (elementWrapperType(TRUE, TRUE) returns 0,
            // which is not `''`).
            let wrapper = match opt_text(o, "element_wrapper_type").as_str() {
                "0" => String::new(),
                "" => "div".to_owned(),
                t => t.to_owned(),
            };
            object.insert("wrapper_element", Value::str(&wrapper));
            if !wrapper.is_empty() {
                let mut classes = Vec::new();
                if default_classes {
                    classes.push("views-field".to_owned());
                    classes.push(format!("views-field-{field_class}"));
                }
                let extra = opt_text(o, "element_wrapper_class");
                if !extra.is_empty() {
                    classes.push(extra);
                }
                let mut a = PhpArray::new();
                if !classes.is_empty() {
                    a.insert("class", php::list(&classes));
                }
                object.insert("wrapper_attributes", attribute_value(a));
            }
            let label = opt_text(o, "label");
            object.insert("label", Value::str(&label));
            if !label.is_empty() {
                if o.get("element_label_colon")
                    .is_some_and(rupal_typed_data::php::to_bool)
                {
                    object.insert("label_suffix", Value::str(": "));
                    object.insert("has_label_colon", Value::Bool(true));
                }
                let label_element = match opt_text(o, "element_label_type").as_str() {
                    "0" => String::new(),
                    "" => "span".to_owned(),
                    t => t.to_owned(),
                };
                object.insert("label_element", Value::str(&label_element));
                if !label_element.is_empty() {
                    let mut classes = Vec::new();
                    if default_classes {
                        classes.push("views-label".to_owned());
                        classes.push(format!("views-label-{field_class}"));
                    }
                    let extra = opt_text(o, "element_label_class");
                    if !extra.is_empty() {
                        classes.push(extra);
                    }
                    let mut a = PhpArray::new();
                    if !classes.is_empty() {
                        a.insert("class", php::list(&classes));
                    }
                    object.insert("label_attributes", attribute_value(a));
                }
            }
            fields.insert(id.as_str(), Value::Array(object));
        }
        out.push(arr(&[
            (
                "#theme",
                php::list(&view.build_theme_functions("views_view_fields")),
            ),
            (
                "#view",
                Value::Array(arr(&[
                    ("id", Value::str(&view.config.id)),
                    ("current_display", Value::str(&view.display_id)),
                    ("fields", Value::Array(fields)),
                ])),
            ),
            ("#options", Value::Array(PhpArray::new())),
            ("#row", Value::Null),
        ]));
    }
    out
}

/// `ViewsThemeHooks::preprocessViewsViewFields()`: the fields computed by
/// [`fields_rows`].
pub fn preprocess_views_view_fields(v: &mut PhpArray) {
    let fields = php::arr(&php::arr(v, "view"), "fields");
    v.insert("fields", Value::Array(fields));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_positions_like_php() {
        // Horizontal: rows of `columns` cells.
        assert_eq!(
            grid_positions(5, 2, true),
            vec![(0, 0), (0, 1), (1, 0), (1, 1), (2, 0)]
        );
        // Vertical with remainders: the first column is one row longer.
        assert_eq!(
            grid_positions(5, 2, false),
            vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1)]
        );
        assert_eq!(
            grid_positions(4, 2, false),
            vec![(0, 0), (1, 0), (0, 1), (1, 1)]
        );
    }

    #[test]
    fn gmdate_r_matches_php() {
        // php -r 'echo gmdate("r", 1796189432);'
        assert_eq!(gmdate_r(1_796_189_432), "Wed, 02 Dec 2026 05:30:32 +0000");
        assert_eq!(gmdate_r(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(gmdate_r(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000");
    }
}
