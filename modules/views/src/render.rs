//! Rendering a view: the `view` element (`views-element-container`), the
//! `views_view` theme hook, the table style (`ViewsThemeHooks::
//! preprocessViewsViewTable()` and default_admin's alter), the field
//! outputs (`views_view_field`), the exposed form (`ViewsExposedForm` with
//! the `basic` plugin) and the views form of the bulk form
//! (`ViewsFormMainForm` + `BulkForm::viewsForm()` + default_admin's alter).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::values::attribute_value;

use crate::executable::ViewExecutable;
use crate::handlers::{FieldPlugin, FilterEnv};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn s(v: &str) -> Value {
    Value::str(v)
}

fn list(items: &[&str]) -> Value {
    php::list(items)
}

/// The node values that the content view's fields print (PHP loads the
/// entities; the fields read these values).
#[derive(Debug, Clone, Default)]
pub struct NodeRow {
    /// `nid`.
    pub nid: i64,
    /// `title`.
    pub title: String,
    /// `type`.
    pub bundle: String,
    /// `status`.
    pub status: bool,
    /// `changed`.
    pub changed: i64,
    /// `uid`.
    pub uid: i64,
    /// The author's `name`.
    pub author: String,
    /// `langcode`.
    pub langcode: String,
    /// The table style's row class (`getRowClass()`, `watchdog` rows).
    pub row_class: String,
    /// `$view->row_index` (the `counter` field).
    pub row_index: usize,
    /// The columns of the result row (`$row->{$alias}`): the values of the
    /// field plugins that add their column.
    pub raw: Vec<(String, Option<String>)>,
    /// The loaded node in the content language, for the entity fields
    /// that render through their formatter ([`EntityFieldKind::Formatter`]).
    pub page: Option<Arc<rupal_module_node::view::NodePage>>,
}

/// How a node row renders an `EntityField`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityFieldKind {
    /// A field the row renders from its own columns (title, type, author,
    /// status, changed, ID).
    Row,
    /// A field of the row's node rendered with its formatter
    /// (`EntityFieldRenderer`): needs the loaded node.
    Formatter,
    /// A field of another entity (through a relationship): not ported.
    Other,
}

/// The kind of an `EntityField` of a node row.
#[must_use]
pub fn entity_field_kind(field: &crate::handlers::Field) -> EntityFieldKind {
    let formatter = field.item.text("type");
    match (field.item.field.as_str(), formatter.as_str()) {
        ("title" | "type" | "name", _)
        | ("status", "boolean")
        | ("changed", "timestamp")
        | ("nid", "" | "number_integer") => EntityFieldKind::Row,
        _ if field.item.relationship == "none"
            && (field.item.table == "node_field_data"
                || field.item.table.starts_with("node__")) =>
        {
            EntityFieldKind::Formatter
        }
        _ => EntityFieldKind::Other,
    }
}

/// The formatter of an entity field item: its `type`, else the field
/// type's default formatter.
#[must_use]
pub fn entity_field_formatter(field: &crate::handlers::Field, field_type: &str) -> Option<String> {
    let t = field.item.text("type");
    if !t.is_empty() {
        return Some(t);
    }
    rupal_entity::field_type::field_type_info(field_type)
        .and_then(|i| i.default_formatter)
        .map(str::to_owned)
}

/// `EntityField::getItems()` + `renderItems()` of a field of the row's
/// node: the field rendered by its formatter in the `_custom` view mode
/// with a hidden label, its deltas (`delta_offset`, `delta_limit`,
/// `delta_reversed`, `delta_first_last`) joined by `separator` or listed
/// (`multi_type` `ul`/`ol`).
fn formatter_field_output(
    ctx: &PageContext,
    field: &crate::handlers::Field,
    page: &rupal_module_node::view::NodePage,
) -> Option<PhpArray> {
    let o = &field.item.options;
    let name = match field.item.text("entity_field") {
        n if n.is_empty() => field.item.field.clone(),
        n => n,
    };
    // A field of another bundle: an empty value.
    let Some(def) = page.fields.iter().find(|f| f.name == name) else {
        return Some(arr(&[("#markup", s(&crate::fields::finish(o, None)))]));
    };
    let formatter = entity_field_formatter(field, &def.field_type)?;
    let stored = match o.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let settings = rupal_field::formatter::settings(&formatter, &stored).ok()?;
    let component = rupal_field::entity_view::DisplayComponent {
        name,
        formatter: Some(formatter),
        label: "hidden".into(),
        settings,
        third_party_settings: PhpArray::new(),
        weight: Value::Int(0),
        region: "content".into(),
    };
    let env = rupal_module_node::view::PageEnvironment::new(page, ctx);
    let object = rupal_module_node::view::node_object(ctx, page);
    let element = rupal_module_node::view::field_element(&env, &object, &component, "_custom")
        .ok()
        .flatten()?;
    let mut items: Vec<Value> = element
        .iter()
        .filter(|(k, _)| matches!(k, rupal_php_compat::ArrayKey::Int(_)))
        .map(|(_, v)| v.clone())
        .collect();
    // EntityField::getItems(): the delta options.
    if php::truthy(o, "delta_reversed") {
        items.reverse();
    }
    let int = |k: &str| o.get(k).map_or(0, rupal_typed_data::php::to_int);
    let offset = usize::try_from(int("delta_offset")).unwrap_or(0);
    let limit = usize::try_from(int("delta_limit")).unwrap_or(0);
    let all = items.len();
    let mut items: Vec<Value> = if php::truthy(o, "delta_first_last") {
        items
            .into_iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || *i + 1 == all)
            .map(|(_, v)| v)
            .collect()
    } else {
        items.into_iter().skip(offset).collect()
    };
    if limit > 0 {
        items.truncate(limit);
    }
    if items.is_empty() {
        return Some(arr(&[("#markup", s(&crate::fields::finish(o, None)))]));
    }
    // advancedRender() of a MultiItemsFieldHandlerInterface: renderText()
    // per item. The item wrappers get
    // their tokens in `row_outputs()`.
    let alter = php::arr(o, "alter");
    if crate::render_text::needed(&alter) {
        items = items
            .into_iter()
            .map(|item| {
                let item = match item {
                    Value::Array(a) => a,
                    other => arr(&[("#markup", other)]),
                };
                Value::Array(crate::render_text::item_wrapper(&alter, item))
            })
            .collect();
    }
    // renderItems(): one item as it is; more as a list or joined by the
    // separator (Xss::filterAdmin()).
    let multi_type = match field.item.text("multi_type") {
        t if t.is_empty() => "separator".to_owned(),
        t => t,
    };
    if items.len() > 1 && matches!(multi_type.as_str(), "ul" | "ol") {
        let mut list = PhpArray::new();
        for i in items {
            list.push(i);
        }
        return Some(arr(&[
            ("#theme", s("item_list")),
            ("#items", Value::Array(list)),
            ("#title", Value::Null),
            ("#list_type", s(&multi_type)),
        ]));
    }
    let separator = rupal_component::xss::filter_admin(
        &match o.get("separator") {
            Some(v) => php::to_str(v),
            None => ", ".to_owned(),
        },
        &rupal_routing::default_filter_protocols(),
    );
    let count = items.len();
    let mut out = PhpArray::new();
    for (i, item) in items.into_iter().enumerate() {
        let mut child = match item {
            Value::Array(a) => a,
            other => arr(&[("#markup", other)]),
        };
        if i + 1 < count {
            let suffix = format!(
                "{}{separator}",
                php::to_str(child.get("#suffix").unwrap_or(&Value::Null))
            );
            child.insert("#suffix", rupal_render::markup::markup_value(&suffix));
        }
        out.push(Value::Array(child));
    }
    Some(out)
}

impl NodeRow {
    /// `$row->{$alias}`.
    #[must_use]
    pub fn value(&self, alias: &str) -> Option<&str> {
        self.raw
            .iter()
            .find(|(k, _)| k == alias)
            .and_then(|(_, v)| v.as_deref())
    }
}

/// A link that an entity link field rendered in the current row: what
/// `Links::getLinks()` reads from `$this->view->field[$id]`
/// (`last_render_text`, `options['alter']['url']`).
#[derive(Debug, Clone)]
pub struct RowLink {
    /// The field ID.
    pub field: String,
    /// The link text (markup).
    pub title: String,
    /// The link URL.
    pub url: rupal_routing::Url,
}

/// `$entity->access($operation)` of a node row for the entity links
/// (NodeAccessControlHandler with node's `hook_node_access()`; node grants
/// are not consulted, like the other row renderers).
fn node_row_access(ctx: &PageContext, row: &NodeRow, operation: &str) -> bool {
    let a = &ctx.account;
    if a.has_permission("bypass node access") {
        return true;
    }
    if !a.has_permission("access content") {
        return false;
    }
    let own = a.uid != 0 && i64::try_from(a.uid).ok() == Some(row.uid);
    let bundle = &row.bundle;
    match operation {
        "view" => {
            row.status
                || (own && a.has_permission("view own unpublished content"))
                || a.has_permission("view any unpublished content")
        }
        "update" => {
            a.has_permission(&format!("edit any {bundle} content"))
                || (own && a.has_permission(&format!("edit own {bundle} content")))
        }
        "delete" => {
            a.has_permission(&format!("delete any {bundle} content"))
                || (own && a.has_permission(&format!("delete own {bundle} content")))
        }
        _ => false,
    }
}

/// The output of the simple field plugins of a node row ([`crate::fields::output`]): `boolean`, `date`, `numeric`, `standard`,
/// `url`, `markup`, `custom`, the entity links and `dropbutton`. `None`
/// for other plugins.
fn simple_field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field: &crate::handlers::Field,
    row: &NodeRow,
    destination: &str,
    links: &mut Vec<RowLink>,
) -> Option<PhpArray> {
    use crate::fields::{Output, Target};
    let o = &field.item.options;
    let value = field.field_alias.as_deref().and_then(|a| row.value(a));
    let format_value = field.alias("format").and_then(|a| row.value(a));
    let request = &view.ctx.env.request;
    let format = |t: i64, kind: &str, f: &str, tz: &str| {
        rupal_module_node::view::format_date(&ctx.config, t, kind, f, tz)
    };
    let facts = crate::fields::DateFacts {
        now: request.now,
        timezone: &request.timezone,
        format: &format,
    };
    let access = |op: &str| node_row_access(ctx, row, op);
    // EntityLink::renderLink() with `output_url_as_text`: `$url->toString()`
    // of the entity's URL (`absolute`), without the destination of the edit
    // and delete links (it is an `alter.query` of renderAsLink() only).
    if matches!(
        field.plugin,
        FieldPlugin::EntityLink | FieldPlugin::EntityLinkEdit | FieldPlugin::EntityLinkDelete
    ) && php::truthy(o, "output_url_as_text")
    {
        let op = match field.plugin {
            FieldPlugin::EntityLinkEdit => "update",
            FieldPlugin::EntityLinkDelete => "delete",
            _ => "view",
        };
        if !access(op) {
            return Some(arr(&[("#markup", s(&crate::fields::finish(o, Some(""))))]));
        }
        let url = entity_link_url(
            field.plugin,
            row.nid,
            &row.langcode,
            None,
            php::truthy(o, "absolute"),
        );
        return Some(crate::render_text::url_text(&url));
    }
    let out = crate::fields::output(field, value, format_value, &facts, &access)?;
    Some(match out {
        Output::Text(t) => arr(&[("#markup", s(&t))]),
        Output::Processed { text, format } => arr(&[
            ("#type", s("processed_text")),
            ("#text", s(&text)),
            ("#format", s(&format)),
            ("#langcode", s(&ctx.request.language.interface)),
        ]),
        Output::Link { text, target } => {
            let url = match target {
                Target::UserPath(path) => rupal_routing::Url {
                    target: rupal_routing::UrlTarget::Unrouted {
                        uri: format!("base:{path}"),
                        external: false,
                    },
                    options: PhpArray::new(),
                },
                Target::Entity(_) => entity_link_url(
                    field.plugin,
                    row.nid,
                    &row.langcode,
                    Some(destination),
                    php::truthy(o, "absolute"),
                ),
            };
            if matches!(target_kind(field.plugin), Some(())) {
                links.push(RowLink {
                    field: field.item.id.clone(),
                    title: text.clone(),
                    url: url.clone(),
                });
            }
            arr(&[
                ("#type", s("link")),
                ("#title", rupal_render::markup::markup_value(&text)),
                ("#url", rupal_theme::values::url_value(&url)),
            ])
        }
        Output::Dropbutton => {
            // Links::getLinks(): the fields of `fields` that rendered a
            // link in this row, with the destination.
            let with_destination = o
                .get("destination")
                .is_none_or(rupal_typed_data::php::to_bool);
            let mut items = PhpArray::new();
            for id in dropbutton_fields(o) {
                let Some(link) = links.iter().find(|l| l.field == id) else {
                    continue;
                };
                let mut url = link.url.clone();
                if with_destination {
                    url.options.insert(
                        "query",
                        Value::Array(arr(&[("destination", s(destination))])),
                    );
                }
                items.insert(
                    id.as_str(),
                    Value::Array(arr(&[
                        ("title", rupal_render::markup::markup_value(&link.title)),
                        ("url", rupal_theme::values::url_value(&url)),
                    ])),
                );
            }
            if items.is_empty() {
                arr(&[("#markup", s(&crate::fields::finish(o, Some(""))))])
            } else {
                let mut el = arr(&[("#type", s("dropbutton")), ("#links", Value::Array(items))]);
                rupal_form::admin_elements::with_element_info(&mut el, "dropbutton", &ctx.theme);
                el
            }
        }
    })
}

/// `EntityLink::getUrlInfo()` of a node row: the canonical, edit or delete
/// URL in the row's language, the edit and delete links with the
/// destination (`alter.query`, `None`: the URL as text), absolute with the
/// `absolute` option.
#[must_use]
pub fn entity_link_url(
    plugin: FieldPlugin,
    nid: i64,
    langcode: &str,
    destination: Option<&str>,
    absolute: bool,
) -> rupal_routing::Url {
    let mut url = match plugin {
        FieldPlugin::EntityLinkEdit | FieldPlugin::EntityLinkDelete => {
            let route = if plugin == FieldPlugin::EntityLinkEdit {
                "entity.node.edit_form"
            } else {
                "entity.node.delete_form"
            };
            let mut p = PhpArray::new();
            p.insert("node", Value::Int(nid));
            let langcode = if langcode.is_empty() { "en" } else { langcode };
            let mut options = arr(&[("language", s(langcode))]);
            if let Some(d) = destination {
                options.insert("query", Value::Array(arr(&[("destination", s(d))])));
            }
            rupal_routing::Url::from_route(route, p, options)
        }
        _ => node_url(nid, langcode, None, None),
    };
    if absolute {
        url.options.insert("absolute", Value::Bool(true));
    }
    url
}

/// The entity link plugins (their link is a dropbutton link).
fn target_kind(plugin: FieldPlugin) -> Option<()> {
    matches!(
        plugin,
        FieldPlugin::EntityLink | FieldPlugin::EntityLinkEdit | FieldPlugin::EntityLinkDelete
    )
    .then_some(())
}

/// The `fields` option of a `dropbutton` field (the checked field IDs).
#[must_use]
pub fn dropbutton_fields(options: &PhpArray) -> Vec<String> {
    match options.get("fields") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
            .filter(|v| !v.is_empty() && v != "0")
            .collect(),
        _ => Vec::new(),
    }
}

/// Loads the values of the result rows (`entity_load_multiple`). In a
/// workspace the nodes it tracks load their tracked revision
/// (`EntityOperations::entityPreload()`).
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, NodeRow>, rupal_database::Error> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    for row in select_node_rows(conn, "node_field_data", "nid", ids).await? {
        out.insert(row.nid, row);
    }
    let tracked = crate::workspaces::tracked_revisions(conn, "node", ids).await?;
    if !tracked.is_empty() {
        let revisions: Vec<i64> = tracked.values().copied().collect();
        for row in select_node_rows(conn, "node_field_revision", "vid", &revisions).await? {
            // The bundle is not a revision column.
            if let Some(live) = out.get_mut(&row.nid) {
                *live = NodeRow {
                    bundle: std::mem::take(&mut live.bundle),
                    ..row
                };
            }
        }
    }
    Ok(out)
}

/// The node rows of `table` (`node_field_data` or `node_field_revision`)
/// whose `key` is one of `keys`, in the default translation.
async fn select_node_rows(
    conn: &rupal_database::Connection,
    table: &str,
    key: &str,
    keys: &[i64],
) -> Result<Vec<NodeRow>, rupal_database::Error> {
    let mut q = conn.select(table, Some("n"));
    let revision = table == "node_field_revision";
    let columns: &[&str] = if revision {
        &["nid", "title", "status", "changed", "uid", "langcode"]
    } else {
        &[
            "nid", "title", "type", "status", "changed", "uid", "langcode",
        ]
    };
    q.fields("n", columns);
    q.left_join(
        "users_field_data",
        Some("u"),
        "[u].[uid] = [n].[uid] AND [u].[default_langcode] = 1",
        rupal_database::Args::new(),
    );
    q.add_field("u", "name", Some("author"));
    q.condition(
        &format!("n.{key}"),
        rupal_database::CondValue::list(keys.iter().copied()),
        "IN",
    );
    q.condition("n.default_langcode", 1, "=");
    let mut out = Vec::new();
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| {
            row.columns()
                .iter()
                .find(|(k, _)| k == c)
                .map(|(_, v)| v.clone())
                .unwrap_or(rupal_database::Value::Null)
        };
        let text = |c: &str| get(c).to_php_string().unwrap_or_default();
        let int = |c: &str| get(c).as_i64().unwrap_or(0);
        out.push(NodeRow {
            nid: int("nid"),
            title: text("title"),
            bundle: text("type"),
            status: int("status") == 1,
            changed: int("changed"),
            uid: int("uid"),
            author: text("author"),
            langcode: text("langcode"),
            row_class: String::new(),
            row_index: 0,
            raw: Vec::new(),
            page: None,
        });
    }
    Ok(out)
}

/// A handler option that defaults to TRUE.
fn default_true(options: &PhpArray, key: &str) -> bool {
    options.get(key).is_none_or(rupal_typed_data::php::to_bool)
}

/// `Html::cleanCssIdentifier()` for the IDs views uses.
fn css(id: &str) -> String {
    rupal_component::html::clean_css_identifier(
        id,
        rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
    )
}

/// `$node->toUrl()`: the entity language is the `language` option (the
/// prefix of a multilingual site, `hreflang`).
fn node_url(
    nid: i64,
    langcode: &str,
    destination: Option<&str>,
    aria: Option<&str>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    p.insert("node", Value::Int(nid));
    let langcode = if langcode.is_empty() { "en" } else { langcode };
    let mut options = arr(&[("language", s(langcode))]);
    if let Some(d) = destination {
        options.insert("query", Value::Array(arr(&[("destination", s(d))])));
    }
    if let Some(a) = aria {
        options.insert("attributes", Value::Array(arr(&[("aria-label", s(a))])));
    }
    rupal_routing::Url::from_route("entity.node.canonical", p, options)
}

fn route_url(
    route: &str,
    nid: i64,
    langcode: &str,
    destination: &str,
    aria: &str,
) -> rupal_routing::Url {
    let options = node_url(nid, langcode, Some(destination), Some(aria)).options;
    let mut p = PhpArray::new();
    p.insert("node", Value::Int(nid));
    rupal_routing::Url::from_route(route, p, options)
}

/// `EntityField::advancedRender()` / the other field plugins: the field's
/// output render array for one row.
pub(crate) fn field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field_id: &str,
    plugin: FieldPlugin,
    row: &NodeRow,
    destination: &str,
    links: &mut Vec<RowLink>,
) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    if let Some(out) = simple_field_output(ctx, view, field, row, destination, links) {
        return Some(out);
    }
    match plugin {
        FieldPlugin::NodeBulkForm
        | FieldPlugin::EntityLinkEdit
        | FieldPlugin::EntityLinkDelete
        | FieldPlugin::RenderedEntity
        | FieldPlugin::MediaLibrarySelectForm
        | FieldPlugin::BulkForm
        | FieldPlugin::UserBulkForm
        | FieldPlugin::CommentBulkForm
        | FieldPlugin::CommentedEntity
        | FieldPlugin::UserRoles
        | FieldPlugin::Custom
        | FieldPlugin::Standard
        | FieldPlugin::MachineName
        | FieldPlugin::Date
        | FieldPlugin::DblogMessage
        | FieldPlugin::DblogOperations
        | FieldPlugin::Numeric
        | FieldPlugin::EntityLabel
        | FieldPlugin::Boolean
        | FieldPlugin::Markup
        | FieldPlugin::Url
        | FieldPlugin::Dropbutton
        | FieldPlugin::EntityLink => None,
        // Counter::getValue() through FieldPluginBase::render(): the number.
        FieldPlugin::Counter => Some(arr(&[(
            "#markup",
            s(&view
                .counter_value(&field.item.options, row.row_index)
                .to_string()),
        )])),
        // LanguageField (`field_language`, the `language` formatter without
        // native names): the language name.
        FieldPlugin::FieldLanguage => {
            let name = ctx
                .config
                .string(&format!("language.entity.{}", row.langcode), &["label"])
                .unwrap_or_else(|| row.langcode.clone());
            Some(arr(&[("#plain_text", s(&name))]))
        }
        FieldPlugin::EntityOperations => {
            let mut links = PhpArray::new();
            let edit = route_url(
                "entity.node.edit_form",
                row.nid,
                &row.langcode,
                destination,
                &format!("Edit {}", row.title),
            );
            links.insert(
                "edit",
                rupal_module_node::node_type::operation("Edit", &edit, None),
            );
            let delete = route_url(
                "entity.node.delete_form",
                row.nid,
                &row.langcode,
                destination,
                &format!("Delete {}", row.title),
            );
            let dialog = arr(&[
                ("class", list(&["use-ajax"])),
                ("data-dialog-type", s("modal")),
                (
                    "data-dialog-options",
                    s(&rupal_page::json::encode(&Value::Array(arr(&[(
                        "width",
                        Value::Int(880),
                    )])))),
                ),
            ]);
            links.insert(
                "delete",
                rupal_module_node::node_type::operation("Delete", &delete, Some(dialog)),
            );
            let view_url = node_url(
                row.nid,
                &row.langcode,
                Some(destination),
                Some(&format!("View {}", row.title)),
            );
            links.insert(
                "view",
                rupal_module_node::node_type::operation("View", &view_url, None),
            );
            Some(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            ))
        }
        FieldPlugin::EntityField => {
            let settings = match field.item.options.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let formatter = field.item.text("type");
            Some(match (field.item.field.as_str(), formatter.as_str()) {
                ("title", _) => {
                    let url = node_url(row.nid, &row.langcode, None, None);
                    if !php::truthy(&settings, "link_to_entity") {
                        return Some(arr(&[("#plain_text", s(&row.title))]));
                    }
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&row.title)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])
                }
                ("type", _) => {
                    let label = ctx
                        .config
                        .string(&format!("node.type.{}", row.bundle), &["name"])
                        .unwrap_or_else(|| row.bundle.clone());
                    arr(&[("#plain_text", s(&label))])
                }
                ("name", _) => {
                    let user = rupal_module_node::view::UserInfo {
                        uid: row.uid,
                        name: row.author.clone(),
                        active: true,
                    };
                    arr(&[
                        ("#theme", s("username")),
                        (
                            "#account",
                            rupal_module_node::view::account_object(
                                &user,
                                ctx.account.has_permission("access user profiles"),
                            ),
                        ),
                    ])
                }
                ("status", "boolean") => {
                    let key = if row.status {
                        "format_custom_true"
                    } else {
                        "format_custom_false"
                    };
                    arr(&[(
                        "#markup",
                        s(&php::to_str(settings.get(key).unwrap_or(&Value::Null))),
                    )])
                }
                ("changed", "timestamp") => {
                    let fmt = |kind: &str| {
                        rupal_module_node::view::format_date(&ctx.config, row.changed, kind, "", "")
                    };
                    let datetime = rupal_module_node::view::format_date(
                        &ctx.config,
                        row.changed,
                        "custom",
                        "Y-m-d\\TH:i:sP",
                        "",
                    );
                    arr(&[
                        ("#theme", s("time")),
                        (
                            "#attributes",
                            Value::Array(arr(&[
                                ("datetime", s(&datetime)),
                                ("title", s(&fmt("long"))),
                            ])),
                        ),
                        ("#text", s(&fmt("short"))),
                    ])
                }
                // IntegerFormatter (the default formatter of the ID, no
                // thousand separator): the number as markup.
                ("nid", "" | "number_integer") => arr(&[("#markup", s(&row.nid.to_string()))]),
                _ => match &row.page {
                    Some(page) if entity_field_kind(field) == EntityFieldKind::Formatter => {
                        formatter_field_output(ctx, field, page)?
                    }
                    _ => arr(&[("#plain_text", s(&row.langcode))]),
                },
            })
        }
    }
}

/// The `views_view_field` element of one cell (`FieldPluginBase::theme()`
/// with the suggestions of `buildThemeFunctions()`).
pub(crate) fn field_theme(
    view: &ViewExecutable,
    field_id: &str,
    output: PhpArray,
    is_published: Option<bool>,
) -> PhpArray {
    let hooks = view.field_theme_functions(field_id);
    let mut field = arr(&[("output", Value::Array(output))]);
    if let Some(p) = is_published {
        field.insert("is_published", Value::Bool(p));
    }
    let names: Vec<&str> = hooks.iter().map(String::as_str).collect();
    arr(&[("#theme", list(&names)), ("#field", Value::Array(field))])
}

/// `TableSort::getQueryParameters()` + `exposed_raw_input` with `order` and
/// `sort`: the query string of a header link.
fn header_query(
    request: &[(String, String)],
    exposed: &[(String, String)],
    field: &str,
    sort: &str,
) -> String {
    // `getExposedInput()` (the request query in parse_str() shape, then the
    // exposed defaults) with `order` and `sort`.
    let pairs: Vec<(String, String)> = request
        .iter()
        .filter(|(k, _)| k != "order" && k != "sort" && k != "q")
        .cloned()
        .collect();
    let mut a = rupal_page::context::query_array(&pairs);
    for (k, v) in exposed {
        if !a.contains_key(k.as_str()) {
            a.insert(k.as_str(), s(v));
        }
    }
    a.remove("order");
    a.remove("sort");
    a.insert("order", s(field));
    a.insert("sort", s(sort));
    format!("?{}", rupal_component::url_helper::build_query(&a))
}

/// The variables of `views_view_table` (`preprocessViewsViewTable()` and
/// default_admin's `sortable-heading` class), computed with the view.
fn table_variables(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[(NodeRow, Vec<(String, PhpArray)>)],
    exposed_raw: &[(String, String)],
    empty_area: &PhpArray,
) -> PhpArray {
    let o = &view.style_options;
    let info = php::arr(o, "info");
    let active = view.table_sort.active.clone().unwrap_or_default();
    let order = if view.table_sort.order.is_empty() {
        "asc".to_owned()
    } else {
        view.table_sort.order.clone()
    };
    let request: Vec<(String, String)> = ctx.request.query.clone();
    let mut header = PhpArray::new();
    let mut fields_css = PhpArray::new();
    let mut ids = rupal_component::html::HtmlIds::new();
    ids.set_is_ajax(view.is_ajax);
    let mut responsive = false;
    let mut has_labels = false;
    for f in view
        .fields
        .iter()
        .filter(|f| !php::truthy(&f.item.options, "exclude"))
    {
        let id = f.item.id.as_str();
        let mut class = css(id);
        if active == id {
            class.push_str(" is-active");
        }
        fields_css.insert(id, s(&class));
        let column_info = php::arr(&info, id);
        // BulkForm::preRender(): no label in a table header.
        let label = if f.plugin.is_bulk_form() {
            String::new()
        } else {
            f.item.text("label")
        };
        let mut cell = PhpArray::new();
        let sortable = php::truthy(&column_info, "sortable")
            && matches!(
                f.plugin,
                FieldPlugin::EntityField
                    | FieldPlugin::CommentedEntity
                    | FieldPlugin::Standard
                    | FieldPlugin::MachineName
                    | FieldPlugin::Date
                    | FieldPlugin::Numeric
                    | FieldPlugin::EntityLabel
            );
        let mut attrs = PhpArray::new();
        let mut class_list: Vec<String> = Vec::new();
        // elementLabelClasses(): BulkForm::init() sets `select-all`.
        if f.plugin.is_bulk_form() {
            class_list.push("select-all".into());
        }
        if sortable {
            let mut initial = php::to_str(
                column_info
                    .get("default_sort_order")
                    .unwrap_or(&Value::Null),
            );
            if initial.is_empty() {
                initial = "asc".into();
            }
            if active == id {
                initial = if order == "asc" {
                    "desc".into()
                } else {
                    "asc".into()
                };
                cell.insert(
                    "sort_indicator",
                    Value::Array(arr(&[
                        ("#theme", s("tablesort_indicator")),
                        ("#style", s(&initial)),
                    ])),
                );
            }
            cell.insert("url", s(&header_query(&request, exposed_raw, id, &initial)));
            cell.insert("content", s(&label));
            cell.insert("title", tr("sort by @s", &[("@s", s(&label))]));
        } else {
            cell.insert("content", s(&label));
        }
        // FieldPluginBase::defineOptions(): `element_default_classes`
        // defaults to TRUE.
        cell.insert(
            "default_classes",
            Value::Bool(default_true(&f.item.options, "element_default_classes")),
        );
        let resp = php::to_str(column_info.get("responsive").unwrap_or(&Value::Null));
        if !resp.is_empty() {
            class_list.push(resp);
            responsive = true;
        }
        if !class_list.is_empty() {
            attrs.insert("class", php::list(&class_list));
        }
        if !label.is_empty() {
            attrs.insert(
                "id",
                s(&ids.get_unique_id(&format!("view-{id}-table-column"))),
            );
            has_labels = true;
        }
        if active == id {
            attrs.insert(
                "aria-sort",
                s(if order == "asc" {
                    "ascending"
                } else {
                    "descending"
                }),
            );
        }
        // default_admin: a header link with `order` and `sort`.
        if cell.contains_key("url") {
            class_list.push("sortable-heading".into());
            attrs.insert("class", php::list(&class_list));
        }
        cell.insert("attributes", attribute_value(attrs));
        header.insert(id, Value::Array(cell));
    }
    if !has_labels {
        header = PhpArray::new();
    }
    // getRowClass(): the `row_class` option, each word through
    // Html::cleanCssIdentifier() (field tokens are not ported).
    let style_row_class = php::to_str(o.get("row_class").unwrap_or(&Value::Null))
        .split_whitespace()
        .map(|c| {
            rupal_component::html::clean_css_identifier(
                c,
                rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut out_rows = PhpArray::new();
    for (row, outputs) in rows {
        let mut columns = PhpArray::new();
        for f in view
            .fields
            .iter()
            .filter(|f| !php::truthy(&f.item.options, "exclude"))
        {
            let id = f.item.id.as_str();
            let column_info = php::arr(&info, id);
            let mut attrs = PhpArray::new();
            // elementClasses() (the `element_class` option, no tokens), then
            // the responsive priority.
            let mut classes: Vec<String> = Vec::new();
            let element_class = f.item.text("element_class");
            if !element_class.is_empty() {
                classes.push(element_class);
            }
            let resp = php::to_str(column_info.get("responsive").unwrap_or(&Value::Null));
            if !resp.is_empty() {
                classes.push(resp);
            }
            if !classes.is_empty() {
                attrs.insert("class", php::list(&classes));
            }
            if let Some(Value::Array(h)) = header.get(id)
                && let Some(a) = h
                    .get("attributes")
                    .and_then(rupal_theme::values::attribute_array)
                && let Some(hid) = a.get("id")
            {
                let mut h = PhpArray::new();
                h.push(hid.clone());
                attrs.insert("headers", Value::Array(h));
            }
            let mut content = PhpArray::new();
            if let Some((_, o)) = outputs.iter().find(|(k, _)| k == id) {
                content.push(Value::Array(arr(&[(
                    "field_output",
                    Value::Array(o.clone()),
                )])));
            }
            let fcss = php::to_str(fields_css.get(id).unwrap_or(&Value::Null));
            columns.insert(
                id,
                Value::Array(arr(&[
                    (
                        "default_classes",
                        Value::Bool(default_true(&f.item.options, "element_default_classes")),
                    ),
                    ("fields", list(&[fcss.as_str()])),
                    ("attributes", attribute_value(attrs)),
                    ("wrapper_element", s("")),
                    ("content", Value::Array(content)),
                ])),
            );
        }
        let mut row_attrs = PhpArray::new();
        if !row.row_class.is_empty() {
            row_attrs.insert("class", list(&[row.row_class.as_str()]));
        } else if !style_row_class.is_empty() {
            // getRowClass(): the style's `row_class` (the media library's
            // table display).
            row_attrs.insert("class", list(&[style_row_class.as_str()]));
        }
        out_rows.push(Value::Array(arr(&[
            ("columns", Value::Array(columns)),
            ("attributes", attribute_value(row_attrs)),
        ])));
    }
    if out_rows.is_empty() && php::truthy(o, "empty_table") {
        let mut content = PhpArray::new();
        content.push(Value::Array(arr(&[(
            "field_output",
            Value::Array(empty_area.clone()),
        )])));
        let mut colspan_attrs = PhpArray::new();
        colspan_attrs.insert(
            "colspan",
            Value::Int(i64::try_from(header.len()).unwrap_or(0)),
        );
        colspan_attrs.insert("class", list(&["views-empty"]));
        let mut columns = PhpArray::new();
        columns.insert(
            0,
            Value::Array(arr(&[
                ("content", Value::Array(content)),
                ("attributes", attribute_value(colspan_attrs)),
            ])),
        );
        out_rows.push(Value::Array(arr(&[
            ("columns", Value::Array(columns)),
            (
                "attributes",
                attribute_value(arr(&[("class", list(&["odd"]))])),
            ),
        ])));
    }
    let sticky = php::truthy(o, "sticky");
    arr(&[
        ("header", Value::Array(header)),
        ("fields", Value::Array(fields_css)),
        ("rows", Value::Array(out_rows)),
        ("sticky", Value::Bool(sticky)),
        ("caption", s("")),
        ("caption_needed", Value::Bool(false)),
        ("summary", s("")),
        ("description", s("")),
        ("responsive", Value::Bool(responsive && has_labels)),
    ])
}

/// The user values that `user_admin_people`'s fields print.
#[derive(Debug, Clone, Default)]
pub struct UserRow {
    /// `uid`.
    pub uid: i64,
    /// `name`.
    pub name: String,
    /// `status`.
    pub status: bool,
    /// `created`.
    pub created: i64,
    /// `access`.
    pub access: i64,
    /// `langcode`.
    pub langcode: String,
    /// The role IDs (`user__roles`).
    pub roles: Vec<String>,
}

/// Loads the users of the result rows (`entity_load_multiple`).
///
/// # Errors
///
/// A database error.
pub async fn load_user_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, UserRow>, rupal_database::Error> {
    let mut out: HashMap<i64, UserRow> = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("users_field_data", Some("u"));
    q.fields(
        "u",
        &["uid", "name", "status", "created", "access", "langcode"],
    );
    q.condition(
        "u.uid",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    q.condition("u.default_langcode", 1, "=");
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| row.get(c).cloned().unwrap_or(rupal_database::Value::Null);
        let int = |c: &str| get(c).as_i64().unwrap_or(0);
        let uid = int("uid");
        out.insert(
            uid,
            UserRow {
                uid,
                name: get("name").to_php_string().unwrap_or_default(),
                status: int("status") == 1,
                created: int("created"),
                access: int("access"),
                langcode: get("langcode").to_php_string().unwrap_or_default(),
                roles: Vec::new(),
            },
        );
    }
    let mut q = conn.select("user__roles", Some("r"));
    q.fields("r", &["entity_id", "roles_target_id"]);
    q.condition(
        "r.entity_id",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    for row in conn.execute_select(&q).await? {
        let uid = row
            .get("entity_id")
            .and_then(rupal_database::Value::as_i64)
            .unwrap_or(0);
        if let (Some(u), Some(rid)) = (
            out.get_mut(&uid),
            row.get("roles_target_id")
                .and_then(rupal_database::Value::to_php_string),
        ) {
            u.roles.push(rid);
        }
    }
    Ok(out)
}

/// `DateFormatter::formatTimeDiffSince()` against the server request time
/// (`TimestampAgoFormatter` reads `$request->server->get('REQUEST_TIME')`,
/// not the `datetime.time` service).
fn time_ago(timestamp: i64, granularity: i64, format: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let interval = rupal_token::date::format_diff_in("UTC", timestamp, now, granularity)
        .unwrap_or_else(|| "0 seconds".into());
    format.replace("@interval", &rupal_component::html::escape(&interval))
}

/// The output of one field of `user_admin_people` for a user row.
fn user_field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field_id: &str,
    row: &UserRow,
    destination: &str,
    roles: &[(String, String)],
) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    let settings = match field.item.options.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    match field.plugin {
        FieldPlugin::UserBulkForm
        | FieldPlugin::Boolean
        | FieldPlugin::Markup
        | FieldPlugin::Url
        | FieldPlugin::Dropbutton
        | FieldPlugin::EntityLink
        | FieldPlugin::EntityLinkEdit
        | FieldPlugin::EntityLinkDelete
        | FieldPlugin::RenderedEntity
        | FieldPlugin::MediaLibrarySelectForm
        | FieldPlugin::NodeBulkForm
        | FieldPlugin::BulkForm
        | FieldPlugin::CommentBulkForm
        | FieldPlugin::CommentedEntity
        | FieldPlugin::FieldLanguage
        | FieldPlugin::Custom
        | FieldPlugin::Counter
        | FieldPlugin::Standard
        | FieldPlugin::MachineName
        | FieldPlugin::Date
        | FieldPlugin::DblogMessage
        | FieldPlugin::DblogOperations
        | FieldPlugin::Numeric
        | FieldPlugin::EntityLabel => None,
        FieldPlugin::UserRoles => {
            // Roles::preRender(): the labels in role order; PrerenderList.
            let items: Vec<&str> = roles
                .iter()
                .filter(|(id, _)| row.roles.contains(id))
                .map(|(_, l)| l.as_str())
                .collect();
            if items.is_empty() {
                return Some(PhpArray::new());
            }
            let list_type = field.item.text("type");
            Some(arr(&[
                ("#theme", s("item_list")),
                ("#items", php::list(&items)),
                ("#title", Value::Null),
                (
                    "#list_type",
                    s(if list_type.is_empty() {
                        "ul"
                    } else {
                        &list_type
                    }),
                ),
            ]))
        }
        FieldPlugin::EntityOperations => {
            let mut links = PhpArray::new();
            let url = |route: &str, label: &str| {
                let mut p = PhpArray::new();
                p.insert("user", Value::Int(row.uid));
                let options = arr(&[
                    ("language", s("en")),
                    (
                        "query",
                        Value::Array(arr(&[("destination", s(destination))])),
                    ),
                    (
                        "attributes",
                        Value::Array(arr(&[("aria-label", s(&format!("{label} {}", row.name)))])),
                    ),
                ]);
                rupal_routing::Url::from_route(route, p, options)
            };
            links.insert(
                "edit",
                rupal_module_node::node_type::operation(
                    "Edit",
                    &url("entity.user.edit_form", "Edit"),
                    None,
                ),
            );
            links.insert(
                "view",
                rupal_module_node::node_type::operation(
                    "View",
                    &url("entity.user.canonical", "View"),
                    None,
                ),
            );
            Some(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            ))
        }
        FieldPlugin::EntityField => {
            let formatter = field.item.text("type");
            Some(match (field.item.field.as_str(), formatter.as_str()) {
                ("name", _) => {
                    let user = rupal_module_node::view::UserInfo {
                        uid: row.uid,
                        name: row.name.clone(),
                        active: row.status,
                    };
                    arr(&[
                        ("#theme", s("username")),
                        (
                            "#account",
                            rupal_module_node::view::account_object(
                                &user,
                                ctx.account.has_permission("access user profiles"),
                            ),
                        ),
                    ])
                }
                ("status", "boolean") => {
                    let key = if row.status {
                        "format_custom_true"
                    } else {
                        "format_custom_false"
                    };
                    arr(&[(
                        "#markup",
                        s(&php::to_str(settings.get(key).unwrap_or(&Value::Null))),
                    )])
                }
                (column @ ("created" | "access"), "timestamp_ago") => {
                    let value = if column == "created" {
                        row.created
                    } else {
                        row.access
                    };
                    timestamp_ago(&settings, value)
                }
                _ => return None,
            })
        }
    }
}

/// `TimestampAgoFormatter::viewElements()` of one value: `t('never')`
/// (lowercase, a user who never logged in) for 0, else
/// the interval in `past_format`.
pub(crate) fn timestamp_ago(settings: &PhpArray, value: i64) -> PhpArray {
    if value == 0 {
        return arr(&[("#markup", tr("never", &[]))]);
    }
    let granularity = settings
        .get("granularity")
        .map_or(2, rupal_typed_data::php::to_int);
    let format = settings
        .get("past_format")
        .map_or_else(|| "@interval ago".to_owned(), php::to_str);
    arr(&[("#markup", s(&time_ago(value, granularity, &format)))])
}

/// The rows of `user_admin_people` with their field outputs; the first
/// part of each pair stands for the row (`nid` is the user ID: the bulk
/// form key).
pub fn user_row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[UserRow],
    destination: &str,
    roles: &[(String, String)],
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = user_field_output(ctx, view, &f.item.id, row, destination, roles)?;
                    let published = (f.item.id == "status").then_some(row.status);
                    Some((
                        f.item.id.clone(),
                        field_theme(view, &f.item.id, o, published),
                    ))
                })
                .collect();
            let stand_in = NodeRow {
                nid: row.uid,
                title: row.name.clone(),
                langcode: row.langcode.clone(),
                status: row.status,
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}

/// The rows of the result with their field outputs (the bulk form cell is
/// filled from the views form later).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[NodeRow],
    destination: &str,
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let row = &NodeRow {
                row_index: index,
                ..row.clone()
            };
            let mut rendered: Vec<(String, PhpArray)> = Vec::new();
            let mut links: Vec<RowLink> = Vec::new();
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = field_output(
                        ctx,
                        view,
                        &f.item.id,
                        f.plugin,
                        row,
                        destination,
                        &mut links,
                    )?;
                    let o = rewrite(&f.item.id, &f.item.options, o, &rendered);
                    rendered.push((f.item.id.clone(), o.clone()));
                    let published = (f.item.id == "status").then_some(row.status);
                    Some((
                        f.item.id.clone(),
                        field_theme(view, &f.item.id, o, published),
                    ))
                })
                .collect();
            (row.clone(), outputs)
        })
        .collect()
}

/// `FieldPluginBase::renderText()` of one field output: `alter_text`
/// ([`alter_text`]), then the other rewrite options in a
/// [`crate::render_text::wrapper`] (per item of a formatter's items, see
/// [`formatter_field_output`]). `previous` are the outputs of the fields
/// before this one (their `{{ id }}` tokens).
fn rewrite(
    id: &str,
    options: &PhpArray,
    output: PhpArray,
    previous: &[(String, PhpArray)],
) -> PhpArray {
    let alter = php::arr(options, "alter");
    let tokens_with = |own: &PhpArray| {
        let mut t = previous.to_vec();
        t.push((id.to_owned(), own.clone()));
        t
    };
    if !crate::render_text::needed(&alter) {
        return alter_text(options, &tokens_with(&output)).unwrap_or(output);
    }
    // renderText(): an empty original value with `hide_alter_empty` (the
    // default) is not rewritten; the output is the field's empty text.
    let hide_alter_empty = options
        .get("hide_alter_empty")
        .is_none_or(rupal_typed_data::php::to_bool);
    let empty_text = crate::fields::finish(options, None);
    if hide_alter_empty
        && output.len() == 1
        && output.get("#markup").map(php::to_str).as_deref() == Some(empty_text.as_str())
    {
        return output;
    }
    let names = crate::render_text::token_names(&alter);
    let pick = |tokens: &[(String, PhpArray)]| -> Vec<(String, PhpArray)> {
        tokens
            .iter()
            .filter(|(k, _)| names.contains(k))
            .cloned()
            .collect()
    };
    let fill = |list: &mut PhpArray| -> bool {
        let mut any = false;
        for (_, v) in list.iter_mut() {
            if let Value::Array(item) = v
                && crate::render_text::is_item_wrapper(item)
            {
                let value = php::arr(item, "value");
                let tokens = tokens_with(&value);
                let altered = alter_text(options, &tokens).unwrap_or(value);
                let suffix = item.get("#suffix").cloned();
                *item = crate::render_text::wrapper(&alter, altered, pick(&tokens));
                if let Some(sfx) = suffix {
                    item.insert("#suffix", sfx);
                }
                any = true;
            }
        }
        any
    };
    let mut output = output;
    let per_item = match output.get("#items").cloned() {
        Some(Value::Array(mut list)) => {
            let any = fill(&mut list);
            output.insert("#items", Value::Array(list));
            any
        }
        _ => fill(&mut output),
    };
    if per_item {
        return output;
    }
    let tokens = tokens_with(&output);
    let altered = alter_text(options, &tokens).unwrap_or(output);
    crate::render_text::wrapper(&alter, altered, pick(&tokens))
}

/// `FieldPluginBase::renderText()` with "Override the output of this field
/// with custom text" (`alter.alter_text`): `viewsTokenReplace()`, the text
/// as an inline template on the `{{ field }}` tokens of this and the
/// previous fields (their output), the result through
/// `Xss::filterAdmin()`. The other tokens (`{{ field__column }}`,
/// arguments) are not ported: empty.
fn alter_text(options: &PhpArray, rendered: &[(String, PhpArray)]) -> Option<PhpArray> {
    let alter = match options.get("alter") {
        Some(Value::Array(a)) => a,
        _ => return None,
    };
    if !php::truthy(alter, "alter_text") {
        return None;
    }
    let text = php::to_str(alter.get("text").unwrap_or(&Value::Null));
    if text.is_empty() {
        return None;
    }
    let mut context = PhpArray::new();
    for (id, output) in rendered {
        context.insert(id.as_str(), Value::Array(output.clone()));
    }
    // Twig's lexer reads `\r\n` and `\r` as `\n` (MiniJinja keeps them).
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    Some(arr(&[
        ("#type", s("inline_template")),
        ("#template", s(&text)),
        ("#context", Value::Array(context)),
        ("#post_render", list(&[crate::style::XSS_ADMIN_POST_RENDER])),
    ]))
}

/// The `views_view_table` element.
pub fn table_element(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[(NodeRow, Vec<(String, PhpArray)>)],
    exposed_raw: &[(String, String)],
    empty_area: &PhpArray,
) -> PhpArray {
    let vars = table_variables(ctx, view, rows, exposed_raw, empty_area);
    // preprocessViewsViewTable(): `core/drupal.tableheader` only for a sticky
    // header (`user_admin_people` has none).
    let mut libraries = Vec::new();
    if php::truthy(&vars, "sticky") {
        libraries.push(rupal_template::library_map::core::DRUPAL_TABLEHEADER);
    }
    if php::truthy(&vars, "responsive") {
        libraries.push(rupal_template::library_map::core::DRUPAL_TABLERESPONSIVE);
    }
    arr(&[
        (
            "#theme",
            php::list(&view.build_theme_functions("views_view_table")),
        ),
        ("#view", Value::Array(vars)),
        (
            "#attached",
            Value::Array(arr(&[("library", list(&libraries))])),
        ),
    ])
}

/// `Full::render()` / `Mini::render()`: the pager element of the view
/// (`None` without a pager plugin that renders).
#[must_use]
pub fn pager_element(view: &ViewExecutable) -> Option<PhpArray> {
    use crate::pager::PagerKind;
    let o = &view.pager.options;
    let tags = php::arr(o, "tags");
    let tag = |k: &str| tags.get(k).cloned().unwrap_or(Value::Null);
    let mut t = PhpArray::new();
    match view.pager.kind {
        PagerKind::Full => {
            t.insert(0, tag("first"));
            t.insert(1, tag("previous"));
            t.insert(3, tag("next"));
            t.insert(4, tag("last"));
        }
        PagerKind::Mini => {
            t.insert(1, tag("previous"));
            t.insert(3, tag("next"));
        }
        _ => return None,
    }
    let hook = if view.pager.kind == PagerKind::Full {
        "pager"
    } else {
        "views_mini_pager"
    };
    let level = match php::to_str(o.get("pagination_heading_level").unwrap_or(&Value::Null)) {
        l if l.is_empty() => "h4".to_owned(),
        l => l,
    };
    let mut parameters = PhpArray::new();
    for (k, v) in &view.exposed_raw_input {
        parameters.insert(k.as_str(), s(v));
    }
    let mut el = arr(&[
        ("#theme", php::list(&view.build_theme_functions(hook))),
        ("#tags", Value::Array(t)),
        (
            "#element",
            Value::Int(i64::try_from(view.pager.element).unwrap_or(0)),
        ),
        ("#pagination_heading_level", s(&level)),
        ("#parameters", Value::Array(parameters)),
    ]);
    if view.pager.kind == PagerKind::Full {
        let quantity = o.get("quantity").map_or(9, rupal_typed_data::php::to_int);
        el.insert("#quantity", Value::Int(quantity));
    }
    el.insert("#route_name", s("<none>"));
    Some(el)
}

// ---------------------------------------------------------------------------
// Forms.
// ---------------------------------------------------------------------------

/// One exposed widget: identifier, label, select options (`None`: a
/// textfield; a nested array is an optgroup).
pub type ExposedWidget = (String, String, Option<PhpArray>);

/// `ViewsExposedForm` with the `basic` exposed form plugin.
#[derive(Debug, Clone)]
pub struct ExposedForm {
    /// The view ID.
    pub view_id: String,
    /// The display ID.
    pub display_id: String,
    /// The view title (`aria-label`).
    pub title: String,
    /// `#action`.
    pub action: String,
    /// The exposed widgets: identifier, label, options (`None`: textfield).
    pub widgets: Vec<ExposedWidget>,
    /// `exposed_form.options`.
    pub options: PhpArray,
    /// The reset button is shown (exposed input present).
    pub show_reset: bool,
    /// `buildThemeFunctions('views_exposed_form')`.
    pub theme: Vec<String>,
    /// The identifiers of the `in` filters exposed with `multiple`
    /// (`InOperator::valueForm()`: a multiple select without "- Any -").
    pub multiple: Vec<String>,
    /// The exposed sorts (field identifier, label) and the `sort_by` input
    /// (`exposedFormAlter()`; `expose_sort_order` is not ported).
    pub sorts: Vec<(String, String)>,
    /// The chosen sort (the first one without input).
    pub sort_by: Option<String>,
    /// The default of the `sort_order` select (`None`: no select).
    pub sort_order: Option<String>,
}

impl ExposedForm {
    /// The exposed form of a built view.
    pub fn of(view: &ViewExecutable, action: &str, env: &FilterEnv, options: PhpArray) -> Self {
        let mut widgets = Vec::new();
        let mut identifiers = Vec::new();
        let mut multiple = Vec::new();
        for f in view.filters.iter().filter(|f| f.is_exposed()) {
            let id = f.identifier();
            if !f.is_grouped() && php::truthy(&php::arr(&f.item.options, "expose"), "multiple") {
                multiple.push(id.clone());
            }
            identifiers.push(id.clone());
            let label = if f.is_grouped() {
                php::to_str(
                    php::arr(&f.item.options, "group_info")
                        .get("label")
                        .unwrap_or(&Value::Null),
                )
            } else {
                php::to_str(
                    php::arr(&f.item.options, "expose")
                        .get("label")
                        .unwrap_or(&Value::Null),
                )
            };
            let opts = match f.plugin {
                crate::handlers::FilterPlugin::String | crate::handlers::FilterPlugin::Combine
                    if !f.is_grouped() =>
                {
                    None
                }
                _ => Some(f.select_options(env)),
            };
            widgets.push((id, label, opts));
        }
        let show_reset = view
            .ctx
            .query
            .iter()
            .any(|(k, _)| identifiers.contains(k) || k == "order" || k == "sort");
        Self {
            view_id: view.config.id.clone(),
            display_id: view.display_id.clone(),
            title: view.config.label.clone(),
            action: action.to_owned(),
            widgets,
            options,
            show_reset,
            theme: view.build_theme_functions("views_exposed_form"),
            multiple,
            sorts: view.exposed_sorts(),
            sort_by: view.sort_by(),
            sort_order: (view.expose_sort_order && !view.exposed_sorts().is_empty())
                .then(|| view.default_sort_order()),
        }
    }
}

#[async_trait]
impl FormInterface for ExposedForm {
    fn form_id(&self) -> String {
        "views_exposed_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        for (id, _label, options) in &self.widgets {
            let el = match options {
                None => arr(&[
                    ("#type", s("textfield")),
                    ("#size", Value::Int(30)),
                    ("#default_value", s("")),
                ]),
                Some(opts) if self.multiple.contains(id) => {
                    let count = i64::try_from(opts.len()).unwrap_or(0);
                    arr(&[
                        ("#type", s("select")),
                        ("#options", Value::Array(opts.clone())),
                        ("#multiple", Value::Bool(true)),
                        ("#size", Value::Int(count.min(8))),
                        ("#default_value", Value::Array(PhpArray::new())),
                    ])
                }
                Some(opts) => {
                    let mut o = arr(&[("All", tr("- Any -", &[]))]);
                    for (k, v) in opts.iter() {
                        o.insert(k.clone(), v.clone());
                    }
                    arr(&[
                        ("#type", s("select")),
                        ("#options", Value::Array(o)),
                        ("#default_value", s("All")),
                    ])
                }
            };
            form.insert(id.as_str(), Value::Array(el));
        }
        if !self.sorts.is_empty() {
            let mut options = PhpArray::new();
            for (id, label) in &self.sorts {
                options.insert(id.as_str(), s(label));
            }
            let label = self
                .options
                .get("exposed_sorts_label")
                .map_or_else(|| "Sort by".to_owned(), php::to_str);
            form.insert(
                "sort_by",
                Value::Array(arr(&[
                    ("#type", s("select")),
                    ("#options", Value::Array(options)),
                    ("#title", tr(&label, &[])),
                    ("#default_value", s(self.sort_by.as_deref().unwrap_or(""))),
                ])),
            );
            // The `sort_order` select.
            if let Some(default) = &self.sort_order {
                let label = |k: &str| self.options.get(k).map(php::to_str).unwrap_or_default();
                let mut options = PhpArray::new();
                options.insert("ASC", s(&label("sort_asc_label")));
                options.insert("DESC", s(&label("sort_desc_label")));
                form.insert(
                    "sort_order",
                    Value::Array(arr(&[
                        ("#type", s("select")),
                        ("#options", Value::Array(options)),
                        ("#title", tr("Order", &[])),
                        ("#default_value", s(default)),
                    ])),
                );
            }
        }
        let submit_label = php::to_str(self.options.get("submit_button").unwrap_or(&Value::Null));
        let mut actions = arr(&[("#type", s("actions"))]);
        // Html::getUniqueId('edit-submit-' . $view_id): random in an AJAX
        // response (the media library dialog).
        let mut submit_id = format!("edit-submit-{}", css(&self.view_id));
        if rupal_form::ajax::is_ajax_request(&ctx.request) {
            submit_id = format!(
                "{submit_id}--{}",
                rupal_component::crypt::random_bytes_base64(8)
            );
        }
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#name", s("")),
                ("#type", s("submit")),
                ("#value", tr(&submit_label, &[])),
                ("#id", s(&submit_id)),
            ])),
        );
        if php::truthy(&self.options, "reset_button") && self.show_reset {
            let label = php::to_str(
                self.options
                    .get("reset_button_label")
                    .unwrap_or(&Value::Null),
            );
            actions.insert(
                "reset",
                Value::Array(arr(&[
                    ("#value", tr(&label, &[])),
                    ("#type", s("submit")),
                    ("#weight", Value::Int(10)),
                ])),
            );
        }
        form.insert("actions", Value::Array(actions));
        set(&mut form, "#action", s(&self.action));
        set(&mut form, "#theme", php::list(&self.theme));
        set(
            &mut form,
            "#id",
            s(&css(&format!(
                "views_exposed_form-{}-{}",
                self.view_id, self.display_id
            ))),
        );
        let attrs = php::arr_mut(&mut form, "#attributes");
        attrs.insert("class", list(&["views-exposed-form"]));
        // default_admin `form_views_exposed_form_alter`: the label is plain
        // text in an attribute.
        attrs.insert(
            "aria-label",
            s(&format!("Filter the contents of the {} view", self.title)),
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
}

/// What the bulk form submit needs (`BulkForm::viewsFormSubmit()`).
#[derive(Clone)]
pub struct BulkSubmit {
    /// The services of the request.
    pub services: rupal_page::RequestServices,
    /// The current user.
    pub account: rupal_page::PageAccount,
    /// The current path and query (`getDestinationArray()`).
    pub destination: String,
    /// `$this->routeMatch->getRawParameters()->all()`.
    pub route_parameters: PhpArray,
}

impl std::fmt::Debug for BulkSubmit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BulkSubmit")
            .field("uid", &self.account.uid)
            .field("destination", &self.destination)
            .finish_non_exhaustive()
    }
}

/// `ViewsFormMainForm` with `BulkForm::viewsForm()` of `node_bulk_form`
/// and default_admin's form alter; validate and submit run the node
/// actions (`viewsFormValidate()`, `viewsFormSubmit()`).
#[derive(Debug, Clone)]
pub struct ViewsForm {
    /// The submit services (`None`: build only).
    pub submit: Option<BulkSubmit>,
    /// The view ID.
    pub view_id: String,
    /// The display ID.
    pub display_id: String,
    /// The view title.
    pub title: String,
    /// `#action`.
    pub action: String,
    /// The bulk form field ID (`node_bulk_form`), when the view has one.
    pub bulk_field: Option<String>,
    /// The view arguments (`getFormId()` appends them).
    pub args: Vec<String>,
    /// The `media_library_select_form` field.
    pub select: Option<SelectForm>,
    /// The bulk form keys of the rows (base64 JSON `[langcode, id]`).
    pub keys: Vec<String>,
    /// The checkbox titles of the rows (`UserBulkForm`: `Update the user
    /// %name`); empty: `Update this item`.
    pub item_titles: Vec<Value>,
    /// The action options (`getBulkOptions()`).
    pub actions: Vec<(String, String)>,
    /// The style output (`output`).
    pub output: PhpArray,
}

/// The `media_library_select_form` field of a views form
/// (`MediaLibrarySelectForm`).
#[derive(Debug, Clone)]
pub struct SelectForm {
    /// The field ID.
    pub field: String,
    /// The media ID and label of each row.
    pub rows: Vec<(i64, String)>,
    /// `$view->args[0]` (the media type).
    pub media_type: Option<String>,
    /// The query of the AJAX URL of the submit button (`media_library.ui`).
    pub ajax_query: PhpArray,
}

/// `MediaLibrarySelectForm::updateWidget()`.
pub const SELECT_UPDATE_WIDGET: &str =
    "Drupal\\media_library\\Plugin\\views\\field\\MediaLibrarySelectForm::updateWidget";

impl SelectForm {
    /// `MediaLibrarySelectForm::viewsForm()` and default_admin's class of
    /// the submit button.
    fn views_form(&self, form: &mut PhpArray, mut actions: PhpArray) {
        let mut attributes = arr(&[("class", list(&["js-media-library-views-form"]))]);
        if let Some(t) = &self.media_type {
            attributes.insert("data-drupal-media-type", s(t));
        }
        set(form, "#attributes", Value::Array(attributes));
        form.insert(
            "media_library_messages",
            Value::Array(arr(&[
                ("#type", s("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("id", s("media-library-messages"))])),
                ),
                ("#weight", Value::Int(-10)),
            ])),
        );
        let mut boxes = arr(&[("#tree", Value::Bool(true))]);
        for (mid, label) in &self.rows {
            boxes.insert(
                *mid,
                Value::Array(arr(&[
                    ("#type", s("checkbox")),
                    ("#title", tr("Select @label", &[("@label", s(label))])),
                    ("#title_display", s("invisible")),
                    ("#return_value", Value::Int(*mid)),
                ])),
            );
        }
        form.insert(self.field.as_str(), Value::Array(boxes));
        let selection = format!("{}_selection", self.field);
        form.insert(
            selection.as_str(),
            Value::Array(arr(&[
                ("#type", s("hidden")),
                (
                    "#attributes",
                    Value::Array(arr(&[("id", s("media-library-modal-selection"))])),
                ),
            ])),
        );
        if let Some(Value::Array(submit)) = actions.get_mut("submit") {
            submit.insert(
                "#ajax",
                Value::Array(arr(&[
                    (
                        "url",
                        Value::Array(arr(&[(rupal_form::ajax::URL_PATH, s("/media-library"))])),
                    ),
                    (
                        "options",
                        Value::Array(arr(&[("query", Value::Array(self.ajax_query.clone()))])),
                    ),
                    (
                        "callback",
                        list(&[SELECT_UPDATE_WIDGET_CLASS, "updateWidget"]),
                    ),
                ])),
            );
            submit.insert("#value", tr("Insert selected", &[]));
            submit.insert("#button_type", s("primary"));
            submit.insert("#field_id", s(&selection));
            // default_admin FormHooks::formAlter().
            submit.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["media-library-select"]))])),
            );
        }
        form.insert("actions", Value::Array(actions));
    }
}

/// The class of [`SELECT_UPDATE_WIDGET`].
pub const SELECT_UPDATE_WIDGET_CLASS: &str =
    "Drupal\\media_library\\Plugin\\views\\field\\MediaLibrarySelectForm";

/// Puts the processed checkboxes of a [`SelectForm`] into the `content` of
/// the field of each row (the `<!--form-item-...-->` placeholders of
/// `ViewsFormMainForm`).
pub fn place_select_form_fields(form: &mut PhpArray, select: &SelectForm) {
    let boxes = match form.remove(select.field.as_str()) {
        Some(Value::Array(b)) => b,
        _ => PhpArray::new(),
    };
    let Some(Value::Array(output)) = form.get_mut("output") else {
        return;
    };
    // The table style (the media library's `widget_table` display): the
    // checkbox is the content of the field's column.
    if let Some(Value::Array(vars)) = output.get_mut("#view") {
        let Some(Value::Array(rows)) = vars.get_mut("rows") else {
            return;
        };
        for (k, row) in rows.iter_mut() {
            let rupal_php_compat::ArrayKey::Int(i) = k else {
                continue;
            };
            let Some((mid, _)) = usize::try_from(*i).ok().and_then(|i| select.rows.get(i)) else {
                continue;
            };
            let (Some(Value::Array(checkbox)), Value::Array(row)) = (boxes.get(*mid), row) else {
                continue;
            };
            let Some(Value::Array(columns)) = row.get_mut("columns") else {
                continue;
            };
            let Some(Value::Array(column)) = columns.get_mut(select.field.as_str()) else {
                continue;
            };
            let mut content = PhpArray::new();
            content.push(Value::Array(arr(&[(
                "field_output",
                Value::Array(checkbox.clone()),
            )])));
            column.insert("content", Value::Array(content));
        }
        return;
    }
    for (_, set) in output.iter_mut() {
        let Value::Array(set) = set else { continue };
        let Some(Value::Array(rows)) = set.get_mut("#rows") else {
            continue;
        };
        for (k, row) in rows.iter_mut() {
            let rupal_php_compat::ArrayKey::Int(i) = k else {
                continue;
            };
            let Some((mid, _)) = usize::try_from(*i).ok().and_then(|i| select.rows.get(i)) else {
                continue;
            };
            let Some(Value::Array(checkbox)) = boxes.get(*mid) else {
                continue;
            };
            let Value::Array(row) = row else { continue };
            let Some(Value::Array(vars)) = row.get_mut("#view") else {
                continue;
            };
            let Some(Value::Array(fields)) = vars.get_mut("fields") else {
                continue;
            };
            let Some(Value::Array(field)) = fields.get_mut(select.field.as_str()) else {
                continue;
            };
            field.insert("content", Value::Array(checkbox.clone()));
        }
    }
}

#[async_trait]
impl FormInterface for ViewsForm {
    fn form_id(&self) -> String {
        let mut id = format!("views_form_{}_{}", self.view_id, self.display_id);
        for a in &self.args {
            id.push('_');
            id.push_str(a);
        }
        id
    }

    fn base_form_id(&self) -> Option<String> {
        Some("views_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(&mut form, "#prefix", s("<div class=\"views-form\">"));
        set(&mut form, "#suffix", s("</div>"));
        set(&mut form, "#action", s(&self.action));
        let mut output = self.output.clone();
        output.insert("#weight", Value::Int(0));
        form.insert("output", Value::Array(output));
        let mut actions = arr(&[("#type", s("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[("#type", s("submit")), ("#value", tr("Save", &[]))])),
        );
        if let Some(select) = &self.select {
            select.views_form(&mut form, actions);
            return Ok(form);
        }
        let Some(bulk) = &self.bulk_field else {
            return Ok(form);
        };
        // ViewsFormMainForm::buildForm(): `workspace_safe` of the form field
        // (BulkForm::isWorkspaceSafeForm(): the entity type is supported by
        // workspaces or ignored; read by workspaces' form alter).
        let safe = bulk
            .strip_suffix("_bulk_form")
            .and_then(rupal_entity::entity_type::entity_type)
            .is_some_and(|t| {
                rupal_entity::workspaces::is_entity_type_supported(t)
                    || rupal_entity::workspaces::is_entity_type_ignored(t)
            });
        state.set("workspace_safe", Value::Bool(safe));
        // BulkForm::viewsForm(): the tableselect JavaScript.
        rupal_form::php::push(
            rupal_form::php::arr_mut(&mut form, "#attached"),
            "library",
            s(rupal_template::library_map::core::DRUPAL_TABLESELECT),
        );
        if self.keys.is_empty() {
            return Ok(form);
        }
        let mut boxes = arr(&[("#tree", Value::Bool(true))]);
        for (i, key) in self.keys.iter().enumerate() {
            boxes.insert(
                i64::try_from(i).unwrap_or(0),
                Value::Array(arr(&[
                    ("#type", s("checkbox")),
                    (
                        "#title",
                        self.item_titles
                            .get(i)
                            .cloned()
                            .unwrap_or_else(|| tr("Update this item", &[])),
                    ),
                    ("#title_display", s("invisible")),
                    ("#default_value", Value::Null),
                    ("#return_value", s(key)),
                ])),
            );
        }
        form.insert(bulk.as_str(), Value::Array(boxes));
        let mut header = arr(&[("#type", s("container")), ("#weight", Value::Int(-100))]);
        let mut options = PhpArray::new();
        for (k, v) in &self.actions {
            options.insert(k.as_str(), s(v));
        }
        // default_admin moves the bulk form out of the header into
        // `bulk_actions_container` (appended after the build).
        let mut submit = arr(&[
            ("#type", s("submit")),
            ("#value", tr("Apply to selected items", &[])),
            ("#button_type", s("primary")),
        ]);
        submit.insert(
            "#attributes",
            Value::Array(arr(&[("class", list(&["button--small"]))])),
        );
        let label_id = format!("{bulk}_group_label");
        // default_admin's alter of `views_form_media_library*` adds its
        // classes to the header and the bulk form before the bulk form is
        // moved (so `class` comes first).
        let media_library = self.view_id == "media_library";
        let container_attributes = if media_library {
            arr(&[
                (
                    "class",
                    list(&["media-library-views-form__bulk_form", "views-bulk-actions"]),
                ),
                ("data-drupal-views-bulk-actions", s("")),
                ("role", s("group")),
                ("aria-labelledby", s(&label_id)),
            ])
        } else {
            arr(&[
                ("data-drupal-views-bulk-actions", s("")),
                ("class", list(&["views-bulk-actions"])),
                ("role", s("group")),
                ("aria-labelledby", s(&label_id)),
            ])
        };
        if media_library {
            header.insert(
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["media-library-views-form__header"]),
                )])),
            );
        }
        let container = arr(&[
            ("#type", s("container")),
            ("#attributes", Value::Array(container_attributes)),
            (
                "group_label",
                Value::Array(arr(&[
                    ("#type", s("container")),
                    (
                        "#markup",
                        tr(
                            "Perform actions on the selected items in the %view_title view",
                            &[("%view_title", s(&self.title))],
                        ),
                    ),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            ("id", s(&label_id)),
                            ("class", list(&["visually-hidden"])),
                        ])),
                    ),
                    ("#weight", Value::Int(-1)),
                ])),
            ),
            (
                "status",
                Value::Array(arr(&[
                    ("#type", s("container")),
                    ("#markup", tr("No items selected", &[])),
                    ("#weight", Value::Int(-1)),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            (
                                "class",
                                list(&[
                                    "js-views-bulk-actions-status",
                                    "views-bulk-actions__item",
                                    "views-bulk-actions__item--status",
                                    "js-show",
                                ]),
                            ),
                            ("data-drupal-views-bulk-actions-status", s("")),
                        ])),
                    ),
                ])),
            ),
            (
                "action",
                Value::Array(arr(&[
                    ("#type", s("select")),
                    ("#title", tr("Action", &[])),
                    ("#options", Value::Array(options)),
                    ("#empty_option", tr("- Select -", &[])),
                    (
                        "#wrapper_attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&[
                                "views-bulk-actions__item",
                                "views-bulk-actions__item--preceding-actions",
                            ]),
                        )])),
                    ),
                ])),
            ),
            (
                "actions",
                Value::Array(arr(&[
                    ("#type", s("actions")),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["views-bulk-actions__item"]))])),
                    ),
                    ("submit", Value::Array(submit)),
                ])),
            ),
        ]);
        header.insert("#weight", Value::Int(-100));
        form.insert("header", Value::Array(header));
        form.insert("bulk_actions_container", Value::Array(container));
        Ok(form)
    }

    /// `ViewsFormMainForm::validateForm()` → `NodeBulkForm::viewsFormValidate()`.
    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(bulk) = &self.bulk_field else {
            return Ok(());
        };
        if selected_keys(state, bulk).is_empty() {
            // NodeBulkForm / UserBulkForm::emptySelectedMessage().
            let message = if bulk == "user_bulk_form" {
                "No users selected."
            } else if bulk == "comment_bulk_form" {
                "Select one or more comments to perform the update on."
            } else if bulk == "media_bulk_form" {
                // BulkForm::emptySelectedMessage().
                "No items selected."
            } else {
                "No content selected."
            };
            state.set_error_by_name("", tr(message, &[]))?;
        }
        Ok(())
    }

    /// `ViewsFormMainForm::submitForm()` → `BulkForm::viewsFormSubmit()`.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (Some(bulk), Some(submit)) = (&self.bulk_field, &self.submit) else {
            return Ok(());
        };
        let err = |e: String| rupal_form::FormError::Logic(e);
        // Selected keys from the user input, not from the form values.
        let keys = selected_keys(state, bulk);
        let action_id = state
            .get_value("action")
            .map(php::to_str)
            .unwrap_or_default();
        if bulk == "user_bulk_form" {
            if action_id != "user_cancel_user_action" {
                return Err(rupal_form::FormError::NotImplemented(format!(
                    "the user action {action_id}"
                )));
            }
            return user_cancel_action(submit, state, ctx, &keys).await;
        }
        // CommentBulkForm.
        if bulk == "comment_bulk_form" {
            return comment_action(submit, state, ctx, &keys, &action_id).await;
        }
        // The generic `bulk_form` of the media view: the media action
        // plugins are not ported (never run node actions on media IDs).
        if bulk == "media_bulk_form" {
            return Err(rupal_form::FormError::UnknownCallback(
                "media action plugins are not ported".into(),
            ));
        }
        let action = rupal_module_node::actions::load_action(&submit.services.conn, &action_id)
            .await
            .map_err(err)?;
        let mut nodes = Vec::new();
        for key in keys {
            // loadEntityFromBulkFormKey(): base64 JSON `[langcode, id]`.
            let Ok(json) =
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, key.as_bytes())
            else {
                continue;
            };
            let Ok(serde_json::Value::Array(parts)) = serde_json::from_slice(&json) else {
                continue;
            };
            let langcode = parts
                .first()
                .and_then(serde_json::Value::as_str)
                .unwrap_or("en")
                .to_owned();
            let Some(nid) = parts
                .get(1)
                .and_then(serde_json::Value::as_str)
                .and_then(|s| s.parse::<i64>().ok())
            else {
                continue;
            };
            let row = submit
                .services
                .conn
                .fetch_all(
                    "SELECT [type], [title] FROM {node_field_data} WHERE [nid] = :nid AND [langcode] = :langcode",
                    &rupal_database::args![":nid" => nid, ":langcode" => langcode.clone()],
                )
                .await
                .map_err(|e| err(e.to_string()))?;
            let Some(row) = row.first() else { continue };
            let text = |c: &str| {
                row.get(c)
                    .and_then(rupal_database::Value::to_php_string)
                    .unwrap_or_default()
            };
            // content_moderation's ModerationOptOutPublish/Unpublish
            // (`hook_action_info_alter()`): no
            // access on a moderated entity, with a warning.
            let opt_out = match action.plugin {
                rupal_module_node::actions::NodeActionPlugin::Publish => Some("published"),
                rupal_module_node::actions::NodeActionPlugin::Unpublish => Some("unpublished"),
                _ => None,
            };
            let moderated = match opt_out {
                Some(_) => rupal_entity::access::moderation_workflow(
                    &submit.services.conn,
                    "node",
                    &text("type"),
                )
                .await
                .map_err(|e| err(e.to_string()))?
                .is_some(),
                None => false,
            };
            if let (true, Some(verb)) = (moderated, opt_out) {
                let bundle = rupal_config::DatabaseStorage::cached(&submit.services.conn)
                    .read("", &format!("node.type.{}", text("type")))
                    .await
                    .map_err(|e| err(e.to_string()))?
                    .and_then(|v| v.get("name").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_else(|| text("type"));
                ctx.messenger.add_message(
                    tr(
                        &format!(
                            "@bundle @label were skipped as they are under moderation and may not be directly {verb}."
                        ),
                        &[("@bundle", s(&bundle)), ("@label", s("content items"))],
                    ),
                    "warning",
                );
            }
            if moderated
                || !action
                    .plugin
                    .access(&|p| submit.account.has_permission(p), &text("type"))
            {
                ctx.messenger.add_message(
                    tr(
                        "No access to execute %action on the @entity_type_label %entity_label.",
                        &[
                            ("%action", s(&action.label)),
                            ("@entity_type_label", s("Content")),
                            ("%entity_label", s(&text("title"))),
                        ],
                    ),
                    "error",
                );
                continue;
            }
            nodes.push((nid, langcode));
        }
        if nodes.is_empty() {
            return Ok(());
        }
        rupal_module_node::actions::execute(&submit.services, submit.account.uid, &action, &nodes)
            .await
            .map_err(err)?;
        if let Some(route) = action.plugin.confirm_form_route_name() {
            // The current route's raw parameters (`view_id`, `display_id`)
            // become query arguments of the confirm route.
            let query = arr(&[("destination", s(&submit.destination))]);
            state.redirect = Some(rupal_routing::Url::from_route(
                route,
                submit.route_parameters.clone(),
                arr(&[("query", Value::Array(query))]),
            ));
        } else {
            let count = i64::try_from(nodes.len()).unwrap_or(0);
            let message = if count == 1 {
                "%action was applied to @count item."
            } else {
                "%action was applied to @count items."
            };
            ctx.messenger.add_message(
                tr(
                    message,
                    &[("%action", s(&action.label)), ("@count", Value::Int(count))],
                ),
                "status",
            );
        }
        Ok(())
    }
}

/// `CancelUser::executeMultiple()` through `BulkForm::viewsFormSubmit()`:
/// the accounts the current user may
/// delete go to the private tempstore `user_user_operations_cancel` (their
/// IDs, Rust format), then the redirect to the confirm form
/// (`user.multiple_cancel_confirm`) with the destination.
async fn user_cancel_action(
    submit: &BulkSubmit,
    state: &mut FormState,
    ctx: &FormContext,
    keys: &[String],
) -> rupal_form::Result<()> {
    let conn = &submit.services.conn;
    let label = rupal_config::DatabaseStorage::cached(conn)
        .read("", "system.action.user_cancel_user_action")
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?
        .and_then(|v| v.get("label").map(php::to_str))
        .unwrap_or_else(|| "Cancel the selected user account(s)".into());
    let mut uids = Vec::new();
    for key in keys {
        let Ok(json) =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, key.as_bytes())
        else {
            continue;
        };
        let Ok(serde_json::Value::Array(parts)) = serde_json::from_slice(&json) else {
            continue;
        };
        let Some(uid) = parts
            .get(1)
            .and_then(serde_json::Value::as_str)
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(account) = rupal_module_user::cancel::load_account(conn, uid)
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?
        else {
            continue;
        };
        // UserAccessControlHandler `delete`: never the anonymous user;
        // `administer users`, or the own account with `cancel account`.
        let account_ref = &submit.account;
        let access = uid != 0
            && (account_ref.has_permission("administer users")
                || (uid == account_ref.uid && account_ref.has_permission("cancel account")));
        if !access {
            ctx.messenger.add_message(
                tr(
                    "No access to execute %action on the @entity_type_label %entity_label.",
                    &[
                        ("%action", s(&label)),
                        ("@entity_type_label", s("User")),
                        ("%entity_label", s(&account.name)),
                    ],
                ),
                "error",
            );
            continue;
        }
        uids.push(serde_json::json!(uid));
    }
    if uids.is_empty() {
        return Ok(());
    }
    let current = submit.account.uid;
    rupal_module_user::cancel::cancel_tempstore(&submit.services, current)
        .set(&current.to_string(), serde_json::Value::Array(uids))
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
    let query = arr(&[("destination", s(&submit.destination))]);
    state.redirect = Some(rupal_routing::Url::from_route(
        "user.multiple_cancel_confirm",
        submit.route_parameters.clone(),
        arr(&[("query", Value::Array(query))]),
    ));
    Ok(())
}

/// `loadEntityFromBulkFormKey()`: the base64 JSON `[langcode, id]` of a
/// bulk form key.
fn bulk_form_key(key: &str) -> Option<(String, i64)> {
    let json =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, key.as_bytes()).ok()?;
    let serde_json::Value::Array(parts) = serde_json::from_slice(&json).ok()? else {
        return None;
    };
    let langcode = parts
        .first()
        .and_then(serde_json::Value::as_str)
        .unwrap_or("en")
        .to_owned();
    let id = parts
        .get(1)
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())?;
    Some((langcode, id))
}

/// `BulkForm::viewsFormSubmit()` of `comment_bulk_form`: each selected
/// comment the action may run on (else the "No access" error), then
/// `$action->execute()`; the delete action redirects to its confirm form
/// with the destination, the others report "%action was applied to @count
/// item(s).".
async fn comment_action(
    submit: &BulkSubmit,
    state: &mut FormState,
    ctx: &FormContext,
    keys: &[String],
    action_id: &str,
) -> rupal_form::Result<()> {
    use rupal_module_comment::actions;
    let err = |e: String| rupal_form::FormError::Logic(e);
    let conn = &submit.services.conn;
    let action = actions::load_action(conn, action_id).await.map_err(err)?;
    let mut comments = Vec::new();
    for key in keys {
        let Some((langcode, cid)) = bulk_form_key(key) else {
            continue;
        };
        let Some(comment) = actions::load_bulk_comment(conn, cid, &langcode)
            .await
            .map_err(err)?
        else {
            continue;
        };
        if !action.plugin.access(
            &|p| submit.account.has_permission(p),
            submit.account.uid,
            comment.owner,
            comment.published,
        ) {
            ctx.messenger.add_message(
                tr(
                    "No access to execute %action on the @entity_type_label %entity_label.",
                    &[
                        ("%action", s(&action.label)),
                        ("@entity_type_label", s("Comment")),
                        ("%entity_label", s(&comment.label)),
                    ],
                ),
                "error",
            );
            continue;
        }
        comments.push(comment);
    }
    if comments.is_empty() {
        return Ok(());
    }
    actions::execute(&submit.services, submit.account.uid, &action, &comments)
        .await
        .map_err(err)?;
    if let Some(route) = action.plugin.confirm_form_route_name() {
        let query = arr(&[("destination", s(&submit.destination))]);
        state.redirect = Some(rupal_routing::Url::from_route(
            route,
            submit.route_parameters.clone(),
            arr(&[("query", Value::Array(query))]),
        ));
    } else {
        let count = i64::try_from(comments.len()).unwrap_or(0);
        let message = if count == 1 {
            "%action was applied to @count item."
        } else {
            "%action was applied to @count items."
        };
        ctx.messenger.add_message(
            tr(
                message,
                &[("%action", s(&action.label)), ("@count", Value::Int(count))],
            ),
            "status",
        );
    }
    Ok(())
}

/// `array_filter($form_state->getUserInput()[$bulk])`: the selected bulk
/// form keys.
fn selected_keys(state: &FormState, bulk: &str) -> Vec<String> {
    let input = state.input.clone().unwrap_or_default();
    match input.get(bulk) {
        Some(Value::Array(a)) => a
            .iter()
            .map(|(_, v)| php::to_str(v))
            .filter(|v| !v.is_empty() && v != "0")
            .collect(),
        _ => Vec::new(),
    }
}

/// [`place_bulk_form`] for the `default` style with the `fields` row: each
/// processed checkbox becomes the `content` of the bulk form field of its
/// row (`views_view_fields`), the bulk actions go after the hidden
/// elements.
pub fn place_bulk_form_fields(form: &mut PhpArray, bulk_field: &str) {
    let boxes = match form.remove(bulk_field) {
        Some(Value::Array(b)) => b,
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(container)) = form.get_mut("bulk_actions_container") {
        container.insert("#weight", Value::Int(1000));
    }
    let Some(Value::Array(output)) = form.get_mut("output") else {
        return;
    };
    for (_, set) in output.iter_mut() {
        let Value::Array(set) = set else { continue };
        let Some(Value::Array(rows)) = set.get_mut("#rows") else {
            continue;
        };
        for (k, row) in rows.iter_mut() {
            let rupal_php_compat::ArrayKey::Int(i) = k else {
                continue;
            };
            let Some(Value::Array(checkbox)) = boxes.get(*i) else {
                continue;
            };
            let Value::Array(row) = row else { continue };
            let Some(Value::Array(vars)) = row.get_mut("#view") else {
                continue;
            };
            let Some(Value::Array(fields)) = vars.get_mut("fields") else {
                continue;
            };
            let Some(Value::Array(field)) = fields.get_mut(bulk_field) else {
                continue;
            };
            field.insert("content", Value::Array(checkbox.clone()));
        }
    }
}

/// After the build: the checkboxes go into the table cells (PHP renders
/// them into the `<!--form-item-...-->` placeholders of the output), and
/// default_admin's `bulk_actions_container` goes after the hidden elements
/// (the form alter runs after `prepareForm()`).
pub fn place_bulk_form(form: &mut PhpArray, bulk_field: &str) {
    let boxes = match form.remove(bulk_field) {
        Some(Value::Array(b)) => b,
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(container)) = form.get_mut("bulk_actions_container") {
        // After the hidden elements, like an element added by the form
        // alter after `prepareForm()`.
        container.insert("#weight", Value::Int(1000));
    }
    let Some(Value::Array(output)) = form.get_mut("output") else {
        return;
    };
    let Some(Value::Array(vars)) = output.get_mut("#view") else {
        return;
    };
    let Some(Value::Array(rows)) = vars.get_mut("rows") else {
        return;
    };
    for (k, row) in rows.iter_mut() {
        let rupal_php_compat::ArrayKey::Int(i) = k else {
            continue;
        };
        let Some(Value::Array(checkbox)) = boxes.get(*i) else {
            continue;
        };
        let Value::Array(row) = row else { continue };
        let Some(Value::Array(columns)) = row.get_mut("columns") else {
            continue;
        };
        let Some(Value::Array(cell)) = columns.get_mut(bulk_field) else {
            continue;
        };
        let mut content = PhpArray::new();
        content.push(Value::Array(arr(&[(
            "field_output",
            Value::Array(checkbox.clone()),
        )])));
        cell.insert("content", Value::Array(content));
    }
}

// ---------------------------------------------------------------------------
// Preprocess callbacks.
// ---------------------------------------------------------------------------

/// `ViewsThemeHooks::preprocessViewsView()`.
pub fn preprocess_views_view(v: &mut PhpArray) {
    let view = php::arr(v, "view");
    for (k, from) in [
        ("id", "id"),
        ("display_id", "current_display"),
        ("dom_id", "dom_id"),
    ] {
        v.insert(k, view.get(from).cloned().unwrap_or(Value::Null));
    }
    let id = php::to_str(view.get("id").unwrap_or(&Value::Null));
    v.insert("css_name", s(&css(&id)));
    v.insert("title", s(""));
    // The display's `css_class`, then ContextualThemeHooks::preprocess()
    // with the view element's `#contextual_links` (`view_array`).
    let mut classes: Vec<String> = Vec::new();
    let css_class = php::to_str(view.get("css_class").unwrap_or(&Value::Null));
    if !css_class.is_empty() {
        let sanitized: Vec<String> = css_class.split(' ').map(css).collect();
        v.insert("css_class", s(&sanitized.join(" ")));
        classes.extend(sanitized);
    }
    let contextual_id = php::to_str(view.get("contextual_id").unwrap_or(&Value::Null));
    if !contextual_id.is_empty() {
        classes.push("contextual-region".into());
        let mut suffix = match v.get("title_suffix") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        suffix.insert(
            "contextual_links",
            Value::Array(arr(&[
                ("#type", s("contextual_links_placeholder")),
                ("#id", s(&contextual_id)),
            ])),
        );
        v.insert("title_suffix", Value::Array(suffix));
    }
    if !classes.is_empty() {
        let mut attrs = v
            .get("attributes")
            .and_then(rupal_theme::values::attribute_array)
            .unwrap_or_default();
        let mut list_ = php::arr(&attrs, "class");
        for c in &classes {
            list_.push(s(c));
        }
        attrs.insert("class", Value::Array(list_));
        v.insert("attributes", rupal_theme::values::attribute_value(attrs));
    }
}

/// `ViewsThemeHooks::preprocessViewsViewTable()`: the variables were
/// computed with the view ([`table_element`]).
pub fn preprocess_views_view_table(v: &mut PhpArray) {
    let vars = php::arr(v, "view");
    for (k, value) in vars.iter() {
        v.insert(k.clone(), value.clone());
    }
}

/// `ViewsThemeHooks::preprocessViewsViewField()`: `output`, and
/// default_admin's `is_published` of the status field.
pub fn preprocess_views_view_field(v: &mut PhpArray) {
    let field = php::arr(v, "field");
    v.insert(
        "output",
        field.get("output").cloned().unwrap_or(Value::Null),
    );
    if let Some(p) = field.get("is_published") {
        v.insert("is_published", p.clone());
    }
}

/// default_admin's `preprocessViewsExposedForm()`: BEM classes of the
/// items.
pub fn default_admin_preprocess_views_exposed_form(v: &mut PhpArray) {
    let Some(Value::Array(form)) = v.get_mut("form") else {
        return;
    };
    let keys: Vec<String> = form
        .iter()
        .filter_map(|(k, _)| {
            let k = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            (!k.starts_with('#')).then_some(k)
        })
        .collect();
    let mut last: Option<String> = None;
    let mut before_actions: Option<String> = None;
    for key in keys {
        let Some(Value::Array(child)) = form.get_mut(key.as_str()) else {
            continue;
        };
        let t = php::to_str(child.get("#type").unwrap_or(&Value::Null));
        if t.is_empty() {
            continue;
        }
        if t == "actions" {
            before_actions = last.clone();
            let attrs = php::arr_mut(child, "#attributes");
            push_class(attrs, "views-exposed-form__item");
            push_class(attrs, "views-exposed-form__item--actions");
        }
        if t != "hidden" && t != "actions" {
            push_class(
                php::arr_mut(child, "#wrapper_attributes"),
                "views-exposed-form__item",
            );
            last = Some(key.clone());
        }
    }
    if let Some(k) = before_actions
        && let Some(Value::Array(child)) = form.get_mut(k.as_str())
    {
        push_class(
            php::arr_mut(child, "#wrapper_attributes"),
            "views-exposed-form__item--preceding-actions",
        );
    }
}

fn push_class(attrs: &mut PhpArray, class: &str) {
    match attrs.get_mut("class") {
        Some(Value::Array(c)) => {
            c.push(s(class));
        }
        _ => {
            attrs.insert("class", list(&[class]));
        }
    }
}

/// Registers the views preprocess callbacks.
#[rupal_hook::hook(rupal_page::hooks::RenderSetup)]
pub fn render_setup(args: &mut rupal_page::hooks::RenderSetupArgs<'_>) {
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsView",
        |v, _| preprocess_views_view(v),
    );
    args.preprocess
        .register("views_ui_preprocess_views_view", |_, _| {});
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewTable",
        |v, _| preprocess_views_view_table(v),
    );
    args.preprocess
        .register("default_admin_preprocess_views_view_table", |_, _| {});
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewField",
        |v, _| preprocess_views_view_field(v),
    );
    args.preprocess.register(
        "default_admin_preprocess_views_view_field__status",
        |_, _| {},
    );
    args.preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsExposedForm",
        |_, _| {},
    );
    args.preprocess
        .register("default_admin_preprocess_views_exposed_form", |v, _| {
            default_admin_preprocess_views_exposed_form(v)
        });
    crate::style::register(args);
    // umami UmamiHooks::preprocessNodeRecipeFull(): the `related_recipes`
    // view and its title, built before the main content renders
    // (`crate::block::RELATED_RECIPES`); nothing for an empty result.
    let c = Arc::clone(args.ctx);
    args.preprocess
        .register("umami_preprocess_node__recipe__full", move |v, _| {
            let Some((_, build)) = c
                .request
                .preloaded
                .iter()
                .find(|(k, _)| k == crate::block::RELATED_RECIPES)
            else {
                return;
            };
            let Value::Array(build) = build else {
                return;
            };
            if build.get("view_build").is_none() {
                // Nothing to show: keep the cacheability that says why.
                if let Some(Value::Array(cache)) = build.get("#cache") {
                    let mut el = PhpArray::new();
                    el.insert("#cache", Value::Array(cache.clone()));
                    let current = match v.get("#cache") {
                        Some(Value::Array(a)) => a.clone(),
                        _ => PhpArray::new(),
                    };
                    v.insert(
                        "#cache",
                        Value::Array(rupal_component::nested_array::merge_deep(&[
                            current,
                            cache.clone(),
                        ])),
                    );
                }
                return;
            }
            v.insert("related_recipes", Value::Array(build.clone()));
            let title = crate::block::display_title(&c, "related_recipes", "related_recipes_block")
                .unwrap_or_default();
            v.insert("related_recipes_title", Value::str(&title));
        });
}
