//! `ViewPageController::handle()`: the controller of the `view.<id>.<display>`
//! routes (and of `system.admin_content`, which `ViewsRouteSubscriber`
//! replaces with the `content` view).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_form::{BuildResult, FormBuilder};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use sha2::Digest;

use crate::data::ViewsData;
use crate::executable::{ViewContext, ViewExecutable};
use crate::handlers::FilterEnv;
use crate::render;
use crate::style;
use crate::{ViewConfig, ViewsError};

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn views_err(e: ViewsError) -> PageError {
    match e {
        ViewsError::NotPorted(m) => PageError::NotImplemented(format!("views: {m}")),
        other => setup(other),
    }
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// `\Drupal\views\Routing\ViewPageController::handle()`.
#[plugin(Controller, id = "Drupal\\views\\Routing\\ViewPageController.handle", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\views\\Routing\\ViewPageController::handle"),
})]
#[derive(Debug)]
pub struct ViewPageController;

impl CreatePlugin<Controller> for ViewPageController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `LanguageFilter::getValueOptions()`: `listLanguages(STATE_ALL |
/// STATE_SITE_DEFAULT | INCLUDE_NEGOTIATED)`: the site default, the
/// negotiated configurable types, then every language (`Language::sort()`:
/// weight, then name). Empty on a monolingual site (the filter has no
/// access there).
fn language_options(ctx: &PageContext, default_langcode: &str) -> Vec<(String, String)> {
    let mut languages: Vec<(i64, String, String)> = ctx
        .config
        .objects
        .iter()
        .filter(|(name, _)| name.starts_with("language.entity."))
        .map(|(_, data)| {
            let text = |k: &str| {
                data.get(k)
                    .map(rupal_page::context::php_text)
                    .unwrap_or_default()
            };
            let weight = text("weight").parse::<i64>().unwrap_or(0);
            (weight, text("id"), text("label"))
        })
        .collect();
    languages.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| rupal_config::entity::strnatcasecmp(a.2.as_bytes(), b.2.as_bytes()))
    });
    if languages.is_empty() {
        return Vec::new();
    }
    let default_name = languages
        .iter()
        .find(|(_, id, _)| id == default_langcode)
        .map(|(_, _, n)| n.clone())
        .unwrap_or_else(|| default_langcode.to_owned());
    let mut out = vec![(
        "***LANGUAGE_site_default***".to_owned(),
        format!("Site's default language ({default_name})"),
    )];
    if let Some(Value::Array(types)) = ctx.config.value("language.types", &["configurable"]) {
        for (_, t) in types.iter() {
            let id = rupal_page::context::php_text(t);
            let name = match id.as_str() {
                "language_interface" => "Interface text",
                "language_content" => "Content",
                _ => continue,
            };
            out.push((
                format!("***LANGUAGE_{id}***"),
                format!("{name} language selected for page"),
            ));
        }
    }
    out.extend(languages.into_iter().map(|(_, id, name)| (id, name)));
    out
}

/// The node bundles (`id`, label) sorted by label (`asort()`).
/// The request facts of the date handlers and the default arguments:
/// the account, the request time and
/// the site's time zone with its offset, the path, the route's `node` and
/// `user` parameters.
async fn request_facts(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<crate::handlers::RequestFacts, PageError> {
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "UTC".into());
    let now = req.services.time.request_time();
    let timezone_offset = crate::date_sql::php_date("Z", now, &timezone)
        .parse()
        .unwrap_or(0);
    let param = |name: &str| {
        ctx.request
            .raw_parameters
            .iter()
            .find(|(k, _)| k == name)
            .and_then(|(_, v)| v.parse::<i64>().ok())
    };
    let node = match param("node") {
        Some(nid) => req
            .services
            .conn
            .fetch_all(
                "SELECT [uid], [created], [changed] FROM {node_field_data} WHERE [nid] = :nid AND [default_langcode] = 1",
                &rupal_database::args![":nid" => nid],
            )
            .await
            .map_err(setup)?
            .first()
            .map(|r| {
                let int = |c: &str| r.get(c).and_then(rupal_database::Value::as_i64).unwrap_or(0);
                crate::handlers::RouteNode {
                    nid,
                    uid: int("uid"),
                    created: int("created"),
                    changed: int("changed"),
                }
            }),
        None => None,
    };
    Ok(crate::handlers::RequestFacts {
        uid: ctx.account.uid,
        roles: ctx.account.roles.clone(),
        now,
        timezone_offset,
        timezone,
        path: ctx.request.path.clone(),
        node,
        user: param("user"),
    })
}

/// `Result::render()` and `Messages::render()` (`None` for the other
/// areas, and when the area does not show).
fn basic_area(
    view: &ViewExecutable,
    item: &crate::handlers::HandlerItem,
    result: &crate::executable::ViewResult,
    empty: bool,
) -> Option<PhpArray> {
    let shows_empty = item
        .options
        .get("empty")
        .is_some_and(rupal_typed_data::php::to_bool);
    match item.plugin_id.as_str() {
        "result" => view
            .result_summary(
                &item.options,
                result.total_rows.unwrap_or(0),
                result.rows.len(),
            )
            .map(|m| arr(&[("#markup", Value::str(&m))])),
        "messages" if !empty || shows_empty => {
            Some(arr(&[("#type", Value::str("status_messages"))]))
        }
        _ => None,
    }
}

fn bundles(ctx: &PageContext) -> Vec<(String, String)> {
    let mut b: Vec<(String, String)> = ctx
        .config
        .objects
        .iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix("node.type.")?;
            let label = v.get("name").and_then(Value::as_str).unwrap_or(id);
            Some((id.to_owned(), label.to_owned()))
        })
        .collect();
    b.sort_by(|a, c| a.1.cmp(&c.1));
    b
}

/// The media types (`media.type.*`, `id`, label) sorted by label.
/// Whether a display of the view has a moderation state handler.
fn view_uses_moderation(config: &ViewConfig) -> bool {
    config.display_ids().any(|id| {
        let Some(d) = config.display(id) else {
            return false;
        };
        ["filters", "fields"].iter().any(|kind| {
            d.option(kind).is_some_and(|v| match v {
                Value::Array(items) => items.iter().any(|(_, item)| {
                    item.get("field").and_then(Value::as_str) == Some("moderation_state")
                }),
                _ => false,
            })
        })
    })
}

/// A `workflows.workflow.*` config of the `content_moderation` type as the
/// moderation state handlers read it: `getStates()` by weight, then label;
/// the moderated bundles of `type_settings.entity_types`.
fn moderation_workflow_info(data: &PhpArray) -> Option<crate::handlers::ModerationWorkflowInfo> {
    let text = |v: Option<&Value>| {
        v.and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default()
    };
    if text(data.get("type")) != "content_moderation" {
        return None;
    }
    let settings = match data.get("type_settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut states: Vec<(i64, String, String)> = match settings.get("states") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|(k, v)| {
                let id = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                let (label, weight) = match v {
                    Value::Array(s) => (
                        text(s.get("label")),
                        s.get("weight").map_or(0, rupal_typed_data::php::to_int),
                    ),
                    _ => (String::new(), 0),
                };
                (weight, label, id)
            })
            .collect(),
        _ => Vec::new(),
    };
    states.sort();
    let mut bundles = Vec::new();
    if let Some(Value::Array(types)) = settings.get("entity_types") {
        for (t, list) in types.iter() {
            let t = String::from_utf8_lossy(&t.to_php_string()).into_owned();
            if let Value::Array(list) = list {
                for (_, b) in list.iter() {
                    bundles.push((t.clone(), text(Some(b))));
                }
            }
        }
    }
    Some(crate::handlers::ModerationWorkflowInfo {
        id: text(data.get("id")),
        label: text(data.get("label")),
        states: states.into_iter().map(|(_, l, id)| (id, l)).collect(),
        bundles,
    })
}

fn media_bundles(ctx: &PageContext) -> Vec<(String, String)> {
    let mut b: Vec<(String, String)> = ctx
        .config
        .objects
        .iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix("media.type.")?;
            let label = v.get("label").and_then(Value::as_str).unwrap_or(id);
            Some((id.to_owned(), label.to_owned()))
        })
        .collect();
    b.sort_by(|a, c| a.1.cmp(&c.1));
    b
}

/// The block types (`block_content.type.*`, `id`, label) sorted by label.
fn block_content_bundles(extra: &[(String, PhpArray)]) -> Vec<(String, String)> {
    let mut b: Vec<(String, String)> = extra
        .iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix("block_content.type.")?;
            let label = v.get("label").and_then(Value::as_str).unwrap_or(id);
            Some((id.to_owned(), label.to_owned()))
        })
        .collect();
    b.sort_by(|a, c| a.1.cmp(&c.1));
    b
}

/// The roles of the page config (`user.role.*`) by weight: the options
/// of the `user_roles` filter and field (without `anonymous` and
/// `authenticated`) and each role's admin flag and permissions.
#[allow(clippy::type_complexity)]
fn roles(
    extra: &[(String, PhpArray)],
) -> (Vec<(String, String)>, Vec<(String, bool, Vec<String>)>) {
    let mut all: Vec<(i64, String, String, bool, Vec<String>)> = extra
        .iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix("user.role.")?;
            let label = v.get("label").and_then(Value::as_str).unwrap_or(id);
            let weight = v.get("weight").map_or(0, rupal_typed_data::php::to_int);
            let admin = v
                .get("is_admin")
                .is_some_and(rupal_typed_data::php::to_bool);
            let perms = match v.get("permissions") {
                Some(Value::Array(p)) => p
                    .iter()
                    .filter_map(|(_, x)| rupal_typed_data::php::to_string(x))
                    .collect(),
                _ => Vec::new(),
            };
            Some((weight, id.to_owned(), label.to_owned(), admin, perms))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    let options = all
        .iter()
        .filter(|r| r.1 != "anonymous" && r.1 != "authenticated")
        .map(|r| (r.1.clone(), r.2.clone()))
        .collect();
    let perms = all.into_iter().map(|r| (r.1, r.3, r.4)).collect();
    (options, perms)
}

/// The scalar values of the request query.
fn scalar_query(query: &PhpArray) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in query.iter() {
        let k = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        match v {
            // `type[]=a&type[]=b`: the values of a multiple exposed filter,
            // in order.
            Value::Array(a) => {
                for (_, item) in a.iter() {
                    if let Some(item) = rupal_typed_data::php::to_string(item) {
                        out.push((k.clone(), item));
                    }
                }
            }
            other => {
                if let Some(v) = rupal_typed_data::php::to_string(other) {
                    out.push((k, v));
                }
            }
        }
    }
    out
}

/// What [`build_display`] gives for a display that renders HTML: the
/// `views_view` element (`ViewExecutable::render()`) and the facts its
/// callers wrap it with (the page controller, the views block).
#[derive(Debug)]
pub(crate) struct DisplayBuild {
    /// The `#theme views_view` element with `#cache`.
    pub element: PhpArray,
    /// `getTitle()`.
    pub title: String,
    /// The display plugin (`page`, `block`, `attachment`).
    pub display_plugin: String,
    /// `show_admin_links`.
    pub show_admin_links: bool,
    /// `!empty($view->result)`.
    pub has_rows: bool,
    /// `block_hide_empty` of the display.
    pub hide_empty: bool,
    /// The main query that ran (`build_info['query']`), with its arguments.
    pub query: Option<(String, rupal_database::Args)>,
}

/// A display build or a response (a feed, a bulk form redirect).
#[derive(Debug)]
pub(crate) enum Built {
    /// HTML output.
    Display(Box<DisplayBuild>),
    /// A whole response.
    Response(ControllerResponse),
}

async fn handle(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let view_id = ctx
        .request
        .route_default("view_id")
        .unwrap_or("")
        .to_owned();
    let display_id = ctx
        .request
        .route_default("display_id")
        .unwrap_or("")
        .to_owned();
    // ViewPageController::handle(): the route parameters of
    // `_view_argument_map`, in order; a missing optional argument (the
    // route default NULL, an empty raw parameter here: a matched path
    // variable is never empty) is not passed (`isset($arg)`).
    let args: Vec<String> = ctx
        .request
        .raw_parameters
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(_, v)| v.clone())
        .collect();
    let build = match build_display(ctx, req, &view_id, &display_id, args).await? {
        Built::Response(r) => return Ok(r),
        Built::Display(b) => *b,
    };
    let DisplayBuild {
        element,
        title,
        display_plugin,
        show_admin_links,
        ..
    } = build;
    let mut wrapper = arr(&[
        ("#theme_wrappers", rupal_form::php::list(&["container"])),
        (
            "#attributes",
            Value::Array(arr(&[(
                "class",
                rupal_form::php::list(&["views-element-container"]),
            )])),
        ),
        ("view", Value::Array(element)),
    ]);
    // ViewPageController: ContextualLinksHelper::addLinks($build, 'page')
    // with the `entity.view.edit_form` link that views_ui gives the display
    // plugins (`views_ui_views_plugins_display_alter()`).
    if show_admin_links
        && display_plugin == "page"
        && ctx.module_exists("contextual")
        && ctx.module_exists("views_ui")
    {
        let links = arr(&[(
            "entity.view.edit_form",
            Value::Array(arr(&[
                (
                    "route_parameters",
                    Value::Array(arr(&[("view", Value::str(&view_id))])),
                ),
                (
                    "metadata",
                    Value::Array(arr(&[
                        ("location", Value::str("page")),
                        ("name", Value::str(&view_id)),
                        ("display_id", Value::str(&display_id)),
                    ])),
                ),
            ])),
        )]);
        wrapper.insert("#contextual_links", Value::Array(links));
        if ctx.account.has_permission("access contextual links") {
            // ContextualLinksSerializer::linksToId() (langcode: the URL
            // language).
            let cid = format!(
                "entity.view.edit_form:view={view_id}:location=page&name={view_id}&display_id={display_id}&langcode={}",
                ctx.request.language.url
            );
            if let Some(Value::Array(view_el)) = wrapper.get_mut("view")
                && let Some(Value::Array(vars)) = view_el.get_mut("#view")
            {
                vars.insert("contextual_id", Value::str(&cid));
            }
        }
    }
    // The routed term of the taxonomy term page that the view takes over,
    // with its translations (status by langcode): content_translation's
    // hreflang links read it (`rupal_module_node::view::TRANSLATIONS_PROP`).
    let mut parameters = Vec::new();
    if ctx.request.route == "entity.taxonomy_term.canonical"
        && let Some(tid) = ctx
            .request
            .raw_parameter("taxonomy_term")
            .and_then(|t| t.parse::<i64>().ok())
    {
        let mut translations = PhpArray::new();
        // A term without translations that the request loaded (the routed
        // term): its row is in the memory cache.
        let field = |f: &str| {
            rupal_entity::memory_cache::field_value("taxonomy_term", tid, f, "value")
                .and_then(|v| v.to_php_string())
        };
        let cached = match (
            rupal_entity::memory_cache::translation_langcodes("taxonomy_term", tid),
            field("langcode"),
            field("status"),
        ) {
            (Some(others), Some(langcode), Some(status)) if others.is_empty() => {
                Some((langcode, status))
            }
            _ => None,
        };
        if let Some((langcode, status)) = cached {
            translations.insert(langcode.as_str(), Value::Int(status.parse().unwrap_or(0)));
        } else {
            let rows = req
                .services
                .conn
                .fetch_all(
                    "SELECT [langcode], [status] FROM {taxonomy_term_field_data} WHERE [tid] = :tid",
                    &rupal_database::args![":tid" => tid],
                )
                .await
                .map_err(setup)?;
            for row in &rows {
                let get = |c: &str| {
                    row.get(c)
                        .and_then(rupal_database::Value::to_php_string)
                        .unwrap_or_default()
                };
                translations.insert(
                    get("langcode").as_str(),
                    Value::Int(get("status").parse().unwrap_or(0)),
                );
            }
        }
        let mut props = PhpArray::new();
        props.insert("tid", Value::Int(tid));
        props.insert(
            rupal_module_node::view::TRANSLATIONS_PROP,
            Value::Array(translations),
        );
        let object = rupal_php_compat::PhpObject {
            class: rupal_php_compat::ClassName::new(crate::style::TERM_CLASS),
            props,
        };
        parameters.push(("taxonomy_term".to_owned(), Value::Object(object)));
    }
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: rupal_render::Element::from_php(&wrapper)?,
        title: Some(page_title(&title)),
        parameters,
    })))
}

/// `Page::execute()`: `#title` is `['#markup' => getTitle(), '#allowed_tags'
/// => Xss::getHtmlTagList()]`. A render array, so an empty view title
/// still prints the empty `<h1 class="page-title">` (the `promoted_content`
/// front page); the markup is not escaped again (a file name with `&` in
/// the title of the files usage page). A non-empty title is passed as the
/// filtered `Markup` (what the array renders to), which the head title,
/// umami's breadcrumb and the dialog title read.
fn page_title(title: &str) -> Value {
    let filtered = rupal_component::xss::filter(
        title,
        Some(rupal_component::xss::HTML_TAGS),
        &rupal_routing::default_filter_protocols(),
    );
    if !filtered.is_empty() {
        return rupal_render::markup::markup_value(&filtered);
    }
    let mut tags = PhpArray::new();
    for t in rupal_component::xss::HTML_TAGS {
        tags.push(Value::str(t));
    }
    Value::Array(arr(&[
        ("#markup", Value::str("")),
        ("#allowed_tags", Value::Array(tags)),
    ]))
}

/// `ViewExecutable::buildRenderable()` of a display inside another page
/// (the media library UI): the `views-element-container` of the display
/// (no contextual links). `req.query` is the view's request query.
///
/// # Errors
///
/// What [`build_display`] gives; a display that answers with a response.
pub async fn view_renderable(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    view_id: &str,
    display_id: &str,
    args: Vec<String>,
) -> Result<PhpArray, PageError> {
    match build_display(ctx, req, view_id, display_id, args).await? {
        Built::Display(b) => Ok(arr(&[
            ("#theme_wrappers", rupal_form::php::list(&["container"])),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    rupal_form::php::list(&["views-element-container"]),
                )])),
            ),
            ("view", Value::Array(b.element)),
        ])),
        Built::Response(_) => Err(PageError::NotImplemented(format!(
            "views display {view_id}.{display_id} inside a page answers with a response"
        ))),
    }
}

/// `ViewExecutable::executeDisplay()` + `render()` of one display with its
/// arguments: the `views_view` element (with the attachments of the
/// display), or a response (a feed, a bulk form submit).
///
/// # Errors
///
/// Unported plugins, a missing view, database errors.
pub(crate) async fn build_display(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    view_id: &str,
    display_id: &str,
    args: Vec<String>,
) -> Result<Built, PageError> {
    build_display_dom(ctx, req, view_id, display_id, args, None).await
}

/// [`build_display`] with the view's DOM ID (`$view->dom_id` of
/// `ViewAjaxController::ajaxView()`); `None`: a new random one.
///
/// # Errors
///
/// As [`build_display`].
pub(crate) async fn build_display_dom(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    view_id: &str,
    display_id: &str,
    args: Vec<String>,
    dom_id: Option<String>,
) -> Result<Built, PageError> {
    build_display_config(ctx, req, view_id, display_id, args, dom_id, None).await
}

/// The preview of a display of a view that is being edited
/// (`ViewUI::renderPreview()`): the display built from the
/// given (tempstore) values instead of the stored config.
#[derive(Debug)]
pub struct Preview {
    /// The `views_view` element of the display (`$executable->preview()`).
    pub element: PhpArray,
    /// `getTitle()`.
    pub title: String,
    /// The main query (`build_info['query']`) and its arguments; `None`
    /// when no query ran.
    pub query: Option<(String, rupal_database::Args)>,
}

/// `$executable->preview($display_id, $args)` of `values` (a view's config
/// values, the Views UI tempstore copy). A display whose argument fails
/// (404/403 on a page) previews as an empty element, like PHP's preview,
/// which does not run `Page::execute()`.
///
/// # Errors
///
/// Unported plugins, database errors; a display that answers with a
/// response (a feed) is not previewed (`NotImplemented`).
pub async fn preview(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    values: PhpArray,
    display_id: &str,
    args: Vec<String>,
) -> Result<Preview, PageError> {
    let view_id = rupal_form::php::str_of(&values, "id");
    match build_display_config(ctx, req, &view_id, display_id, args, None, Some(values)).await {
        Ok(Built::Display(b)) => Ok(Preview {
            element: b.element,
            title: b.title,
            query: b.query,
        }),
        Ok(Built::Response(_)) => Err(PageError::NotImplemented(format!(
            "the preview of views display {view_id}.{display_id} (a response)"
        ))),
        Err(PageError::NotFound | PageError::AccessDenied) => Ok(Preview {
            element: PhpArray::new(),
            title: String::new(),
            query: None,
        }),
        Err(e) => Err(e),
    }
}

/// [`build_display_dom`] of the stored config, or of `values` (a preview).
async fn build_display_config(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    view_id: &str,
    display_id: &str,
    args: Vec<String>,
    dom_id: Option<String>,
    values: Option<PhpArray>,
) -> Result<Built, PageError> {
    let fixed_dom_id = dom_id;
    let view_id = view_id.to_owned();
    let display_id = display_id.to_owned();
    let conn = &req.services.conn;
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let config = match values {
        Some(v) => v,
        None => match storage
            .read("", &format!("views.view.{view_id}"))
            .await
            .map_err(setup)?
        {
            Some(Value::Array(config)) => config,
            _ => return Err(setup(format!("view {view_id} does not exist"))),
        },
    };
    // LanguageConfigFactoryOverride: the interface language's collection
    // (the view labels that locale translated).
    let config = if ctx.request.language.multilingual {
        let collection =
            rupal_config::LanguageConfigOverride::collection(&ctx.request.language.interface);
        match storage
            .read(&collection, &format!("views.view.{view_id}"))
            .await
            .map_err(setup)?
        {
            Some(Value::Array(o)) => {
                rupal_component::nested_array::merge_deep_array(&[config, o], true)
            }
            _ => config,
        }
    } else {
        config
    };
    let config = ViewConfig::from_php(&config).map_err(views_err)?;
    let mut data = ViewsData::collect();
    data.add_field_storages(&field_storages(ctx));
    let account = &ctx.account;
    let users = config.base_table == "users_field_data";
    let watchdog = config.base_table == "watchdog";
    let media = config.base_table == "media_field_data";
    // The options callbacks of the `watchdog` filters: DbLogFilters::getMessageTypes() and RfcLogLevel::getLevels().
    let mut field_options: Vec<crate::handlers::FieldOptions> = Vec::new();
    if watchdog {
        let types = conn
            .fetch_all(
                "SELECT DISTINCT([type]) AS [type] FROM {watchdog} ORDER BY [type]",
                &rupal_database::Args::new(),
            )
            .await
            .map_err(setup)?
            .iter()
            .filter_map(|r| r.get("type").and_then(rupal_database::Value::to_php_string))
            .map(|t| (t.clone(), t))
            .collect();
        field_options.push(("watchdog".into(), "type".into(), types));
        field_options.push((
            "watchdog".into(),
            "severity".into(),
            crate::watchdog::LEVELS
                .iter()
                .enumerate()
                .map(|(i, l)| (i.to_string(), (*l).to_owned()))
                .collect(),
        ));
    }
    // Config entities the page config does not hold (roles, block types).
    let mut extra: Vec<(String, PhpArray)> = Vec::new();
    let block_content = config.base_table == "block_content_field_data";
    let comments = config.base_table == "comment_field_data";
    let config_base_table = config.base_table.clone();
    if users || block_content {
        let mut names = storage.list_all("", "user.role.").await.map_err(setup)?;
        names.extend(
            storage
                .list_all("", "block_content.type.")
                .await
                .map_err(setup)?,
        );
        for (name, data) in storage.read_multiple("", &names).await.map_err(setup)? {
            if let Value::Array(a) = data {
                extra.push((name, a));
            }
        }
    }
    let (roles, role_permissions) = roles(&extra);
    // views_views_query_substitutions() and
    // PluginBase::queryLanguageSubstitutions(): the request's languages.
    let language = &ctx.request.language;
    let default_langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "en".into());
    let mut substitutions = ViewContext::substitutions(account.uid, &|p| account.has_permission(p));
    for (key, value) in &mut substitutions {
        match key.as_str() {
            "***CURRENT_LANGUAGE***" | "***LANGUAGE_language_content***" => {
                value.clone_from(&language.content);
            }
            "***DEFAULT_LANGUAGE***" => value.clone_from(&default_langcode),
            "***LANGUAGE_language_interface***" => value.clone_from(&language.interface),
            _ => {}
        }
    }
    substitutions.push(("***LANGUAGE_language_url***".into(), language.url.clone()));
    substitutions.push((
        "***LANGUAGE_site_default***".into(),
        default_langcode.clone(),
    ));
    // The `content_moderation` workflows of `moderation_state_filter`
    // (`moderated_content`).
    let moderation_workflows = if view_uses_moderation(&config) {
        let names = storage
            .list_all("", "workflows.workflow.")
            .await
            .map_err(setup)?;
        storage
            .read_multiple("", &names)
            .await
            .map_err(setup)?
            .into_iter()
            .filter_map(|(_, data)| match data {
                Value::Array(a) => moderation_workflow_info(&a),
                _ => None,
            })
            .collect()
    } else {
        Vec::new()
    };
    let request = request_facts(ctx, req).await?;
    let env = FilterEnv {
        request,
        moderation_workflows,
        multilingual: language.multilingual,
        languages: language_options(ctx, &default_langcode),
        bundles: if block_content {
            block_content_bundles(&extra)
        } else if media {
            media_bundles(ctx)
        } else if comments {
            vec![("comment".into(), "Default comments".into())]
        } else {
            bundles(ctx)
        },
        node_grants: false,
        substitutions,
        roles: roles.clone(),
        role_permissions,
        permissions: if users {
            crate::permissions::permissions(ctx, &extra)
                .into_iter()
                .map(|p| {
                    let title = rupal_component::html::escape(&p.title());
                    (p.module_name, p.name, title)
                })
                .collect()
        } else {
            Vec::new()
        },
        field_options,
    };
    let vctx = ViewContext {
        query: scalar_query(&req.query),
        env: env.clone(),
        items_per_page: None,
        args: args.clone(),
    };
    let mut view = ViewExecutable::new(config, &display_id, &data, vctx).map_err(views_err)?;
    view.is_ajax = [&req.query, &req.post].iter().any(|a| {
        a.get(rupal_form::ajax::AJAX_REQUEST_PARAMETER)
            .is_some_and(|v| {
                !rupal_render::markup::php_empty(v) && rupal_form::php::to_str(v) != "0"
            })
    });
    let session = rupal_session::UserSession {
        uid: account.uid,
        roles: account.roles.clone(),
        ..rupal_session::UserSession::anonymous()
    };
    let access_account = rupal_access::Account::load(
        conn,
        session,
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(setup)?;
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let actx = rupal_entity::access::EntityAccessContext {
        conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: false,
        content_moderation: ctx.module_exists("content_moderation"),
    };
    let result = view
        .execute(conn, &data, Some((&actx, &access_account)))
        .await
        .map_err(views_err)?;
    let display = view
        .config
        .display(&display_id)
        .ok_or_else(|| setup("display vanished"))?;
    let title = display
        .option("title")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let exposed_options = match display.option_array("exposed_form").get("options") {
        Some(Value::Array(o)) => o.clone(),
        _ => PhpArray::new(),
    };
    let cache_metadata = display.cache_metadata();
    // `css_class` and the cache plugin of the display.
    // The cache plugin: `tag` is permanent, `none` (CachePluginBase::
    // getDefaultCacheMaxAge()) is 0; merged into the element's max-age.
    let cache_type = display
        .option_array("cache")
        .get("type")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_else(|| "tag".into());
    // Time::getDefaultCacheMaxAge(): the output lifespan (0: permanent).
    let cache_lifespan = match display.option_array("cache").get("options") {
        Some(Value::Array(o)) => crate::style::time_cache_lifespan(o),
        _ => 3600,
    };
    let mut css_class = display
        .option("css_class")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let display_plugin = display.plugin();
    let row_option = display.option_array("row");
    // The display option `rendering_language` of the entity rows.
    let row_langcode = style::rendering_langcode(
        ctx,
        display
            .option("rendering_language")
            .and_then(rupal_typed_data::php::to_string)
            .as_deref(),
    );
    // `show_admin_links` (DisplayPluginBase::defineOptions(): TRUE).
    let show_admin_links = display
        .option("show_admin_links")
        .is_none_or(rupal_typed_data::php::to_bool);
    // `use_ajax` and the display path (`ajaxViews` of
    // ViewsThemeHooks::preprocessViewsView()).
    let use_ajax = display
        .option("use_ajax")
        .is_some_and(rupal_typed_data::php::to_bool);
    let display_path = display
        .option("path")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    drop(display);
    crate::media::media_library_pre_render(&mut view, &mut css_class);
    // Page::execute(): a failed argument is a 404, a denied one a 403;
    // in other displays still not ported.
    if view.failed {
        if display_plugin == "page" {
            return Err(PageError::NotFound);
        }
        return Err(PageError::NotImplemented(
            "views argument not found (404)".into(),
        ));
    }
    if view.denied {
        if display_plugin == "page" {
            return Err(PageError::AccessDenied);
        }
        return Err(PageError::NotImplemented(
            "views argument access denied (403)".into(),
        ));
    }
    // InputRequired::preRender(): without exposed input the empty area is
    // the `text_input_required` text in its format.
    if view.empty_result && view.exposed_form == "input_required" {
        let display = view
            .config
            .display(&display_id)
            .ok_or_else(|| setup("display vanished"))?;
        let options = match display.option_array("exposed_form").get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        drop(display);
        let text = |k: &str, d: &str| {
            options
                .get(k)
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_else(|| d.to_owned())
        };
        let content = arr(&[
            (
                "value",
                Value::str(&text(
                    "text_input_required",
                    "Select any filter and click on Apply to see results",
                )),
            ),
            (
                "format",
                Value::str(&text("text_input_required_format", "basic_html")),
            ),
        ]);
        let item = arr(&[
            ("id", Value::str("area")),
            ("table", Value::str("views")),
            ("field", Value::str("area")),
            ("plugin_id", Value::str("text")),
            ("empty", Value::Bool(true)),
            ("content", Value::Array(content)),
        ]);
        view.empty = vec![crate::handlers::Area {
            item: crate::handlers::HandlerItem::from_options("area", &item, &data),
        }];
    }
    let row_plugin = row_option
        .get("type")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_else(|| "fields".into());
    let row_view_mode = match row_option.get("options") {
        Some(Value::Array(o)) => o
            .get("view_mode")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| "teaser".into()),
        _ => "teaser".into(),
    };

    // _buildArguments(): the title of the arguments and the
    // `{{ arguments.<id> }}` / `{{ raw_arguments.<id> }}` substitutions.
    let mut title = title;
    let mut substitutions: Vec<(String, String)> = Vec::new();
    let mut term_arg: Option<style::Term> = None;
    for (i, a) in view.arguments.iter().enumerate() {
        let Some(v) = view.ctx.args.get(i) else { break };
        let arg_title = if a.item.plugin_id == "taxonomy_index_tid" {
            let term = match v.parse::<i64>() {
                Ok(tid) => style::load_term(conn, ctx, tid).await?,
                Err(_) => None,
            };
            // TaxonomyIndexTid::title(): the label of the term's
            // translation in the content language
            // (`getTranslationFromContext()`).
            let mut label = term.as_ref().map(style::Term::label).unwrap_or_default();
            if let Some(t) = &term
                && ctx.request.language.multilingual
            {
                let translated = conn
                    .fetch_field(
                        "SELECT [name] FROM {taxonomy_term_field_data} WHERE [tid] = :tid AND [langcode] = :l",
                        &rupal_database::args![":tid" => t.id(), ":l" => ctx.request.language.content.clone()],
                    )
                    .await
                    .map_err(setup)?
                    .and_then(|v| v.to_php_string());
                if let Some(name) = translated {
                    label = name;
                }
            }
            term_arg = term;
            rupal_component::html::escape(&label)
        } else if a.item.plugin_id == "file_fid" {
            // EntityArgument::titleQuery(): the labels of the files.
            let label = match v.parse::<i64>() {
                Ok(fid) => conn
                    .fetch_all(
                        "SELECT [filename] FROM {file_managed} WHERE [fid] = :fid",
                        &rupal_database::args![":fid" => fid],
                    )
                    .await
                    .map_err(setup)?
                    .first()
                    .and_then(|r| {
                        r.get("filename")
                            .and_then(rupal_database::Value::to_php_string)
                    })
                    .unwrap_or_default(),
                Err(_) => String::new(),
            };
            rupal_component::html::escape(&label)
        } else {
            rupal_component::html::escape(v)
        };
        substitutions.push((format!("{{{{ arguments.{} }}}}", a.item.id), arg_title));
        substitutions.push((
            format!("{{{{ raw_arguments.{} }}}}", a.item.id),
            rupal_component::html::decode_entities(v),
        ));
        if a.item
            .options
            .get("title_enable")
            .is_some_and(rupal_typed_data::php::to_bool)
        {
            let t = a.item.text("title");
            if !t.is_empty() {
                title = t;
            }
        }
    }
    // getTitle(): tokenizeValue() (Twig with escaped values, Xss::filterAdmin).
    for (k, v) in &substitutions {
        title = title.replace(k.as_str(), v);
    }

    let ids: Vec<i64> = result.rows.iter().map(|r| r.id).collect();
    let row_langs: Vec<(i64, Option<String>)> = result
        .rows
        .iter()
        .map(|r| (r.id, r.langcode.clone()))
        .collect();
    if display_plugin == "rest_export" {
        let cache = display_cache(
            &view_id,
            &view,
            &cache_metadata,
            &cache_type,
            cache_lifespan,
        );
        return rest_export(
            ctx,
            req,
            &view,
            &display_id,
            &row_plugin,
            &result.rows,
            access_account,
            cache,
        )
        .await
        .map(Built::Response);
    }
    if display_plugin == "feed" {
        let fields_row = row_plugin == "rss_fields" && config_base_table == "node_field_data";
        if view.style != "rss" || (row_plugin != "node_rss" && !fields_row) {
            return Err(PageError::NotImplemented(format!(
                "views feed with style {} and row {row_plugin}",
                view.style
            )));
        }
        let rows = if fields_row {
            // RssFields: the items from the fields of the
            // node rows.
            let loaded = render::load_rows(conn, &ids).await.map_err(setup)?;
            let mut node_rows: Vec<render::NodeRow> = result
                .rows
                .iter()
                .filter_map(|r| {
                    loaded.get(&r.id).map(|n| render::NodeRow {
                        raw: r.values.clone(),
                        ..n.clone()
                    })
                })
                .collect();
            attach_pages(ctx, conn, &view, &mut node_rows).await?;
            let destination = ctx.request.destination.clone();
            let outputs = render::row_outputs(ctx, &view, &node_rows, &destination);
            let options = match row_option.get("options") {
                Some(Value::Array(o)) => o.clone(),
                _ => PhpArray::new(),
            };
            style::rss_fields_rows(ctx, &view, &options, &outputs)?
        } else {
            style::node_rss_rows(ctx, conn, &view, &ids, &row_view_mode).await?
        };
        let link = format!("{}/", style::site_url(ctx));
        // preprocessViewsViewRss(): `sitename_title` is the site name and
        // its slogan.
        let sitename_title = view
            .config
            .display(&display_id)
            .and_then(|d| d.option("sitename_title").cloned())
            .is_some_and(|v| rupal_typed_data::php::to_bool(&v));
        let rss_title = if sitename_title {
            let name = ctx
                .config
                .string("system.site", &["name"])
                .unwrap_or_default();
            match ctx.config.string("system.site", &["slogan"]) {
                Some(slogan) if !slogan.is_empty() => format!("{name} - {slogan}"),
                _ => name,
            }
        } else {
            title.clone()
        };
        let mut element = style::rss_element(&view, rows, &rss_title, &link);
        let mut attached = PhpArray::new();
        let mut header = PhpArray::new();
        header.push(rupal_form::php::list(&[
            "Content-Type",
            "application/rss+xml; charset=utf-8",
        ]));
        attached.insert("http_header", Value::Array(header));
        element.insert("#attached", Value::Array(attached));
        return Ok(Built::Response(ControllerResponse::Root {
            status: 200,
            content_type: "application/rss+xml; charset=utf-8".into(),
            element: Box::new(rupal_render::Element::from_php(&element)?),
        }));
    }
    // The exposed form action: the view URL through the outbound path
    // processors (the language prefix).
    let path = ctx
        .request
        .language
        .path_in_language(&ctx.request.path, &ctx.request.language.url);
    // `$view->getUrl()` of the widget displays of the media library, which
    // render inside `/media-library` and the node form's dialog (the other
    // displays render on their own route).
    let widget_url = (view_id == "media_library" && display_id.starts_with("widget")).then(|| {
        let mut url = format!("/{}", display_path.trim_start_matches('/'));
        for a in &view.ctx.args {
            url.push('/');
            url.push_str(&rupal_component::url_helper::encode_path(a));
        }
        url
    });
    let path = widget_url.clone().unwrap_or(path);
    let destination = ctx.request.destination.clone();
    let (rows, outputs, item_titles) = if config_base_table == "file_managed" {
        let loaded = crate::files::load_rows(conn, &view, &result.rows)
            .await
            .map_err(setup)?;
        let outputs = crate::files::row_outputs(ctx, &view, &result.rows, &loaded, &destination);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else if block_content {
        let loaded = crate::block_content::load_rows(conn, &ids)
            .await
            .map_err(setup)?;
        let block_rows: Vec<crate::block_content::BlockContentRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = crate::block_content::row_outputs(ctx, &view, &block_rows, &destination);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else if media {
        let media_rows = crate::media::load_translation_rows(conn, &row_langs)
            .await
            .map_err(setup)?;
        let outputs = crate::media::row_outputs(ctx, &view, &media_rows, &destination);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        // MediaLibraryHooks::formViewsFormMediaLibraryPageAlter().
        let titles = if view_id == "media_library" && display_id == "page" {
            media_rows
                .iter()
                .map(|m| rupal_form::php::t("Select @label", &[("@label", Value::str(&m.name))]))
                .collect()
        } else {
            Vec::new()
        };
        (rows, outputs, titles)
    } else if config_base_table == "taxonomy_term_field_data" {
        // The rendering language of the display (`***LANGUAGE_language_content***`).
        let loaded = crate::terms::load_rows(conn, &ids, &ctx.request.language.content)
            .await
            .map_err(setup)?;
        let term_rows: Vec<crate::terms::TermRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = crate::terms::row_outputs(ctx, &view, &term_rows);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else if comments {
        let loaded = crate::comment::load_rows(conn, &ids).await.map_err(setup)?;
        let comment_rows: Vec<crate::comment::CommentRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = crate::comment::row_outputs(ctx, &view, &comment_rows, &destination);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else if config_base_table == "node_field_revision" {
        let loaded = crate::revisions::load_rows(conn, &ids)
            .await
            .map_err(setup)?;
        let revision_rows: Vec<crate::revisions::RevisionRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = crate::revisions::row_outputs(
            ctx,
            &view,
            &revision_rows,
            &destination,
            &env.moderation_workflows,
        );
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else if users {
        let loaded = render::load_user_rows(conn, &ids).await.map_err(setup)?;
        let user_rows: Vec<render::UserRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = render::user_row_outputs(ctx, &view, &user_rows, &destination, &roles);
        let titles = user_rows
            .iter()
            .map(|u| rupal_form::php::t("Update the user %name", &[("%name", Value::str(&u.name))]))
            .collect();
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, titles)
    } else if watchdog {
        let loaded = crate::watchdog::load_rows(conn, &ids)
            .await
            .map_err(setup)?;
        let rows: Vec<crate::watchdog::WatchdogRow> = ids
            .iter()
            .filter_map(|id| loaded.get(id).cloned())
            .collect();
        let outputs = crate::watchdog::row_outputs(ctx, &view, &rows);
        let rows: Vec<render::NodeRow> = outputs.iter().map(|(r, _)| r.clone()).collect();
        (rows, outputs, Vec::new())
    } else {
        let loaded = render::load_rows(conn, &ids).await.map_err(setup)?;
        // One row per result row, with the row's columns (the values of
        // the field plugins that add their column).
        let mut rows: Vec<render::NodeRow> = result
            .rows
            .iter()
            .filter_map(|r| {
                loaded.get(&r.id).map(|n| render::NodeRow {
                    raw: r.values.clone(),
                    ..n.clone()
                })
            })
            .collect();
        attach_pages(ctx, conn, &view, &mut rows).await?;
        let outputs = render::row_outputs(ctx, &view, &rows, &destination);
        (rows, outputs, Vec::new())
    };

    // The exposed form and the views form share the request's HTML IDs.
    let mut builder = FormBuilder::new(rupal_page::form::form_context(ctx, req));
    let mut exposed = render::ExposedForm::of(&view, &path, &env, exposed_options);
    // `$view->getTitle()` in the aria label.
    if !title.is_empty() {
        exposed.title.clone_from(&title);
    }
    let mut state = rupal_form::FormState::new();
    state.method = "get".into();
    state.always_process = true;
    state.no_redirect = true;
    // ViewExecutable::build(): the exposed form only when the display
    // `usesExposed()` (exposed sorts are not ported).
    let mut exposed_form = PhpArray::new();
    if view.filters.iter().any(|f| f.is_exposed()) || !exposed.sorts.is_empty() {
        exposed_form = match builder
            .build_form(&exposed, &mut state)
            .await
            .map_err(setup)?
        {
            BuildResult::Form(f) => f,
            BuildResult::Response(_) => return Err(setup("exposed form response")),
        };
        // ExposedFormPluginBase::renderExposedForm(): a GET form without
        // the build ID, form ID and token.
        for key in ["form_build_id", "form_id", "form_token"] {
            exposed_form.remove(key);
        }
        // MediaLibraryHooks::viewsFormAfterBuild() on the exposed form of the
        // widget displays: no `form-actions` class (the dialog would move
        // "Apply filters" into its button pane).
        if view_id == "media_library"
            && display_id.starts_with("widget")
            && let Some(Value::Array(actions)) = exposed_form.get_mut("actions")
            && let Some(Value::Array(attrs)) = actions.get_mut("#attributes")
            && let Some(Value::Array(classes)) = attrs.get_mut("class")
        {
            let kept: Vec<Value> = classes
                .iter()
                .filter(|(_, c)| rupal_form::php::to_str(c) != "form-actions")
                .map(|(_, c)| c.clone())
                .collect();
            let mut list = PhpArray::new();
            for c in kept {
                list.push(c);
            }
            *classes = list;
        }
        // template_preprocess_views_exposed_form(): the labels are set after
        // the validation (an illegal choice names the element by its key).
        for (id, label, _) in &exposed.widgets {
            if let Some(Value::Array(el)) = exposed_form.get_mut(id.as_str()) {
                el.insert("#title", Value::str(label));
            }
        }
    }
    let exposed_raw = view.exposed_raw_input.clone();
    // renderArea('empty'): the `text` and `text_custom` areas.
    let mut empty = PhpArray::new();
    for area in &view.empty {
        if area.item.plugin_id == "node_listing_empty" {
            // ListingEmpty::render(): an "Add content" link with the
            // access of `entity.node.add_page`.
            let menu = ctx.menu.as_ref().ok_or_else(|| {
                PageError::NotImplemented("node_listing_empty without the menu system".into())
            })?;
            let access = menu
                .access
                .check_named_route("entity.node.add_page", &PhpArray::new())
                .map_err(|e| {
                    PageError::NotImplemented(format!("node_listing_empty access: {e}"))
                })?;
            let url = rupal_routing::Url::from_route(
                "entity.node.add_page",
                PhpArray::new(),
                PhpArray::new(),
            );
            let mut link = PhpArray::new();
            link.insert("url", rupal_theme::values::url_value(&url));
            link.insert(
                "title",
                Value::str(&rupal_string_translation::translate("Add content", "")),
            );
            let mut links = PhpArray::new();
            links.push(Value::Array(link));
            empty.insert(
                area.item.id.as_str(),
                Value::Array(arr(&[
                    ("#theme", Value::str("links")),
                    ("#links", Value::Array(links)),
                    ("#access", Value::Bool(access)),
                ])),
            );
            continue;
        }
        if let Some(el) = basic_area(&view, &area.item, &result, true) {
            empty.insert(area.item.id.as_str(), Value::Array(el));
            continue;
        }
        if !matches!(area.item.plugin_id.as_str(), "text" | "text_custom") {
            continue;
        }
        if let Some(el) = crate::style::text_area(&area.item, true)? {
            empty.insert(area.item.id.as_str(), Value::Array(el));
        }
    }
    // The table style renders the fields row; the default style the
    // `entity:node` row.
    let row_style = matches!(
        view.style.as_str(),
        "default" | "grid_responsive" | "html_list" | "grid"
    );
    let entity_rows = row_style && row_plugin == "entity:node";
    // EntityRow of users: the user in the row's view mode.
    let user_rows = row_style && row_plugin == "entity:user" && users;
    let field_rows = row_style && row_plugin == "fields";
    // An argument summary: the summary style's rows.
    let summary_el = match view.summary.clone() {
        Some((index, aliases)) => {
            Some(summary_element(conn, &view, index, &aliases, &result, &display_plugin).await?)
        }
        None => None,
    };
    if summary_el.is_none()
        && view.style != "table"
        && !rows.is_empty()
        && !entity_rows
        && !user_rows
        && !field_rows
    {
        return Err(PageError::NotImplemented(format!(
            "views style {} with row {row_plugin}",
            view.style
        )));
    }
    // renderArea('header', $empty): the `text` and `text_custom` areas,
    // the `entity` area (a taxonomy term).
    let mut header = PhpArray::new();
    for area in &view.header {
        if area.item.plugin_id == "display_link" {
            if let Some(el) = display_link(&view, &area.item, &req.query, rows.is_empty()) {
                header.insert(area.item.id.as_str(), Value::Array(el));
            }
            continue;
        }
        if matches!(area.item.plugin_id.as_str(), "text" | "text_custom") {
            if let Some(el) = crate::style::text_area(&area.item, rows.is_empty())? {
                header.insert(area.item.id.as_str(), Value::Array(el));
            }
            continue;
        }
        if matches!(area.item.plugin_id.as_str(), "result" | "messages") {
            if let Some(el) = basic_area(&view, &area.item, &result, rows.is_empty()) {
                header.insert(area.item.id.as_str(), Value::Array(el));
            }
            continue;
        }
        if area.item.plugin_id != "entity" {
            return Err(PageError::NotImplemented(format!(
                "views header area {}",
                area.item.plugin_id
            )));
        }
        if rows.is_empty()
            && !area
                .item
                .options
                .get("empty")
                .is_some_and(rupal_typed_data::php::to_bool)
        {
            continue;
        }
        let entity_type = area.item.field.strip_prefix("entity_").unwrap_or_default();
        if entity_type != "taxonomy_term" {
            return Err(PageError::NotImplemented(format!(
                "views entity area of {entity_type}"
            )));
        }
        let mut target = area.item.text("target");
        if area
            .item
            .options
            .get("tokenize")
            .is_some_and(rupal_typed_data::php::to_bool)
        {
            for (k, v) in &substitutions {
                target = target.replace(k.as_str(), v);
            }
        }
        let term = match (&term_arg, target.parse::<i64>()) {
            (Some(t), Ok(tid)) if t.id() == tid => Some(t),
            _ => None,
        };
        let Some(term) = term else {
            return Err(PageError::NotImplemented(format!(
                "views entity area target {target}"
            )));
        };
        // $entity->access('view'): published terms for `access content`.
        let access = account.has_permission("administer taxonomy")
            || (term.published() && account.has_permission("access content"));
        if !access
            && !area
                .item
                .options
                .get("bypass_access")
                .is_some_and(rupal_typed_data::php::to_bool)
        {
            continue;
        }
        let view_mode = area.item.text("view_mode");
        header.insert(
            area.item.id.as_str(),
            Value::Array(style::term_view(ctx, term, &view_mode)?),
        );
    }
    // renderArea('footer', $empty).
    let mut footer = PhpArray::new();
    for area in &view.footer {
        let el = match area.item.plugin_id.as_str() {
            "text" | "text_custom" => crate::style::text_area(&area.item, rows.is_empty())?,
            "result" | "messages" => basic_area(&view, &area.item, &result, rows.is_empty()),
            "display_link" => display_link(&view, &area.item, &req.query, rows.is_empty()),
            other => {
                return Err(PageError::NotImplemented(format!(
                    "views footer area {other}"
                )));
            }
        };
        if let Some(el) = el {
            footer.insert(area.item.id.as_str(), Value::Array(el));
        }
    }
    let (feed_icons, head_links) = style::feed_attachments(ctx, &view, &title);
    let empty_table = view.style == "table"
        && view
            .style_options
            .get("empty_table")
            .is_some_and(rupal_typed_data::php::to_bool);
    let mut rows_el = PhpArray::new();
    if let Some(summary) = summary_el {
        if !result.rows.is_empty() {
            rows_el = summary;
            empty = PhpArray::new();
        }
    } else if entity_rows {
        if !ids.is_empty() {
            let builds = style::node_row_builds(
                ctx,
                conn,
                &row_langs,
                &row_view_mode,
                row_langcode.as_deref(),
            )
            .await?;
            rows_el = style::row_set(&view, builds);
            empty = PhpArray::new();
        }
    } else if user_rows {
        if !rows.is_empty() {
            // EntityRow::defineOptions(): `view_mode` default.
            let view_mode = match row_option.get("options") {
                Some(Value::Array(o)) => o
                    .get("view_mode")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_else(|| "default".into()),
                _ => "default".into(),
            };
            let builds = rows
                .iter()
                .map(|r| {
                    let user = rupal_module_node::view::UserInfo {
                        uid: r.nid,
                        name: r.title.clone(),
                        active: r.status,
                    };
                    rupal_module_node::view::user_view(ctx, &user, &view_mode)
                })
                .collect();
            rows_el = style::row_set(&view, builds);
            empty = PhpArray::new();
        }
    } else if field_rows && !view.fields.iter().any(|f| f.plugin.has_form_elements()) {
        if !rows.is_empty() {
            rows_el = style::row_set(&view, style::fields_rows(&view, &outputs));
            empty = PhpArray::new();
        }
    } else if (!rows.is_empty() || empty_table)
        && !view.fields.iter().any(|f| f.plugin.has_form_elements())
    {
        // DisplayPluginBase::elementPreRender(): the views form only when a
        // field has form elements (`hasFormElements()`: the bulk forms).
        rows_el = render::table_element(ctx, &view, &outputs, &exposed_raw, &empty);
        empty = PhpArray::new();
    } else if !rows.is_empty()
        || empty_table
        || view.fields.iter().any(|f| f.plugin.has_form_elements())
    {
        // The style output inside the views form: the table, or the
        // `default` style's rows of fields; without rows the empty area
        // (elementPreRender(): `$output = $element['#empty']`, the media library tab of a type without
        // media items).
        let table = if rows.is_empty() && !empty_table {
            empty.clone()
        } else if field_rows {
            style::row_set(&view, style::fields_rows(&view, &outputs))
        } else {
            render::table_element(ctx, &view, &outputs, &exposed_raw, &empty)
        };
        let bulk = view
            .fields
            .iter()
            .find(|f| f.plugin.is_bulk_form())
            .map(|f| f.item.id.clone());
        // MediaLibrarySelectForm::viewsForm(): the checkboxes by media ID
        // and the AJAX URL of "Insert selected" (`media_library.ui` with the
        // request query, `ajax_form` and the display ID).
        let select = view
            .fields
            .iter()
            .find(|f| {
                matches!(
                    f.plugin,
                    crate::handlers::FieldPlugin::MediaLibrarySelectForm
                )
            })
            .map(|f| {
                let mut query = req.query.clone();
                query.insert("ajax_form", Value::Bool(true));
                query.insert("views_display_id", Value::str(&display_id));
                render::SelectForm {
                    field: f.item.id.clone(),
                    rows: rows.iter().map(|r| (r.nid, r.title.clone())).collect(),
                    media_type: view.ctx.args.first().cloned(),
                    ajax_query: query,
                }
            });
        let keys = rows
            .iter()
            .map(|r| {
                let json = format!("[\"{}\",\"{}\"]", r.langcode, r.nid);
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, json.as_bytes())
            })
            .collect();
        let views_form = render::ViewsForm {
            submit: Some(render::BulkSubmit {
                services: req.services.clone(),
                account: ctx.account.clone(),
                // getDestinationArray(): the current path and query.
                destination: req.request_uri.clone(),
                route_parameters: {
                    // getRawParameters(): the path variables, then the
                    // route defaults without a leading `_`.
                    let mut p = PhpArray::new();
                    for (k, v) in &ctx.request.raw_parameters {
                        p.insert(k.as_str(), Value::str(v));
                    }
                    for (k, v) in [("view_id", &view_id), ("display_id", &display_id)] {
                        if !p.contains_key(k) {
                            p.insert(k, Value::str(v));
                        }
                    }
                    p
                },
            }),
            view_id: view.config.id.clone(),
            display_id: display_id.clone(),
            title: title.clone(),
            // ViewsForm::buildForm(): the view URL with the request query
            // (`UrlHelper::buildQuery()`, so `+` becomes `%20`).
            action: {
                let mut q = req.query.clone();
                q.remove("_wrapper_format");
                // The view URL through the outbound path processors.
                let language = &ctx.request.language;
                let path = widget_url
                    .clone()
                    .unwrap_or_else(|| language.path_in_language(&ctx.request.path, &language.url));
                if q.is_empty() {
                    path
                } else {
                    format!("{}?{}", path, rupal_component::url_helper::build_query(&q))
                }
            },
            bulk_field: bulk.clone(),
            args: view.ctx.args.clone(),
            select: select.clone(),
            keys,
            item_titles,
            actions: {
                let entity_type = if users {
                    "user"
                } else if comments {
                    "comment"
                } else if media {
                    "media"
                } else {
                    "node"
                };
                let bulk_options = bulk
                    .as_ref()
                    .and_then(|b| view.fields.iter().find(|f| &f.item.id == b))
                    .map(|f| f.item.options.clone())
                    .unwrap_or_default();
                bulk_options_filter(
                    entity_actions(&storage, entity_type).await.map_err(setup)?,
                    &bulk_options,
                )
            },
            output: table,
        };
        let mut state = rupal_form::FormState::new();
        let mut form = match builder
            .build_form(&views_form, &mut state)
            .await
            .map_err(setup)?
        {
            BuildResult::Form(f) => f,
            BuildResult::Response(r) => {
                return Ok(Built::Response(match r.location {
                    Some(location) => ControllerResponse::Redirect {
                        status: r.status,
                        location,
                    },
                    None => ControllerResponse::Response {
                        status: r.status,
                        body: r.content,
                    },
                }));
            }
        };
        if let Some(b) = &bulk {
            if field_rows {
                render::place_bulk_form_fields(&mut form, b);
            } else {
                render::place_bulk_form(&mut form, b);
            }
        }
        if let Some(select) = &select {
            render::place_select_form_fields(&mut form, select);
        }
        // ViewsForm has no form ID classes on the form element (default_admin
        // adds `media-library-views-form`).
        if let Some(Value::Array(attrs)) = form.get_mut("#attributes") {
            if view_id == "media_library" && select.is_some() {
                // `js-media-library-views-form` of viewsForm(), then
                // default_admin's class.
                rupal_form::php::push(attrs, "class", Value::str("media-library-views-form"));
            } else if view_id == "media_library" {
                attrs.insert(
                    "class",
                    rupal_form::php::list(&["media-library-views-form"]),
                );
            } else {
                attrs.remove("class");
            }
        }
        rows_el = form;
        empty = PhpArray::new();
    }
    // `hash('sha256', $id . REQUEST_TIME . mt_rand())`: 64 hex digits.
    let dom_id: String = if let Some(d) = fixed_dom_id {
        d
    } else {
        sha2::Sha256::digest(
            format!(
                "{view_id}{}",
                rupal_component::crypt::random_bytes_base64(16)
            )
            .as_bytes(),
        )
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
    };
    let mut view_vars = arr(&[
        ("id", Value::str(&view_id)),
        ("current_display", Value::str(&display_id)),
        ("dom_id", Value::str(&dom_id)),
    ]);
    if !css_class.is_empty() {
        view_vars.insert("css_class", Value::str(&css_class));
    }
    view_vars.insert(
        "total_rows",
        Value::Int(i64::try_from(result.total_rows.unwrap_or(0)).unwrap_or(0)),
    );
    let mut element = arr(&[
        (
            "#theme",
            rupal_form::php::list(&view.build_theme_functions("views_view")),
        ),
        ("#view", Value::Array(view_vars)),
        // ViewExecutable::$element: the views library.
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                rupal_form::php::list(&["views/views.module"]),
            )])),
        ),
        ("#rows", Value::Array(rows_el)),
        ("#exposed", Value::Array(exposed_form)),
        ("#empty", Value::Array(empty)),
        ("#header", Value::Array(header)),
        ("#footer", Value::Array(footer)),
    ]);
    // `$view->element['#attached']`: the views library, then what the
    // attached feed displays add.
    let mut libraries = vec!["views/views.module"];
    // DblogHooks::viewsPreRender(): the dblog library on `watchdog` views.
    if view.config.base_table == "watchdog" {
        libraries.push("dblog/drupal.dblog");
    }
    // MediaLibraryHooks::viewsPostRender().
    if view_id == "media_library" {
        libraries.push("media_library/view");
    }
    // ViewsThemeHooks::preprocessViewsView(): an AJAX view.
    if use_ajax {
        libraries.push("views/views.ajax");
    }
    let mut attached = arr(&[("library", rupal_form::php::list(&libraries))]);
    if use_ajax {
        let pager_element = i64::try_from(view.pager.element).unwrap_or(0);
        let settings = arr(&[
            ("view_name", Value::str(&view_id)),
            ("view_display_id", Value::str(&display_id)),
            (
                "view_args",
                Value::str(&rupal_component::html::escape(&view.ctx.args.join("/"))),
            ),
            (
                "view_path",
                Value::str(&rupal_component::html::escape(&ctx.request.path)),
            ),
            ("view_base_path", Value::str(&display_path)),
            ("view_dom_id", Value::str(&dom_id)),
            ("pager_element", Value::Int(pager_element)),
        ]);
        // MediaLibraryHooks::viewsPostRender(): the widget displays keep the
        // media library state (the request query) in the AJAX path.
        let mut ajax_path = "/views/ajax".to_owned();
        if view_id == "media_library" && display_id.starts_with("widget") {
            let mut q = req.query.clone();
            q.remove("page");
            if !q.is_empty() {
                ajax_path = format!(
                    "{ajax_path}?{}",
                    rupal_component::url_helper::build_query(&q)
                );
            }
        }
        let mut ajax_views = PhpArray::new();
        ajax_views.insert(
            format!("views_dom_id:{dom_id}").as_str(),
            Value::Array(settings),
        );
        attached.insert(
            "drupalSettings",
            Value::Array(arr(&[(
                "views",
                Value::Array(arr(&[
                    ("ajax_path", Value::str(&ajax_path)),
                    ("ajaxViews", Value::Array(ajax_views)),
                ])),
            )])),
        );
    }
    if !feed_icons.is_empty() {
        let mut icons = PhpArray::new();
        for i in feed_icons {
            icons.push(Value::Array(i));
        }
        element.insert("#feed_icons", Value::Array(icons));
        let mut links = PhpArray::new();
        for l in head_links {
            let mut item = PhpArray::new();
            item.push(Value::Array(l));
            links.push(Value::Array(item));
        }
        attached.insert("html_head_link", Value::Array(links));
    }
    element.insert("#attached", Value::Array(attached));
    // The pager element (`#type pager`) of a full pager is always set; it
    // renders nothing for one page.
    // updatePageInfo(): `pager.manager->createPager()`; the element renders
    // nothing for one page.
    if view.pager.use_pager() && view.pager.items_per_page > 0 {
        ctx.pager.create_pager(
            view.pager.total_items,
            view.pager.items_per_page,
            view.pager.element,
        );
    }
    if let Some(p) = render::pager_element(&view) {
        element.insert("#pager", Value::Array(p));
    }
    let cache = display_cache(
        &view_id,
        &view,
        &cache_metadata,
        &cache_type,
        cache_lifespan,
    );
    element.insert("#cache", Value::Array(cache));
    // ViewExecutable::attachDisplays(): the attachment displays that
    // attach to this display (`Attachment::attachTo()`), each a
    // `#type view` element (`buildRenderable()` + preRenderViewElement():
    // the `views-element-container` wrapper) in `attachment_before` or
    // `attachment_after` of the `views_view` element.
    if display_plugin != "attachment" {
        let attachments: Vec<(String, String, bool)> = view
            .config
            .display_ids()
            .filter_map(|id| {
                let d = view.config.display(id)?;
                if d.plugin() != "attachment" || !d.is_enabled() {
                    return None;
                }
                let attached = d
                    .option_array("displays")
                    .get(display_id.as_str())
                    .is_some_and(rupal_typed_data::php::to_bool);
                if !attached {
                    return None;
                }
                let position = d
                    .option("attachment_position")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_else(|| "before".into());
                // `inherit_arguments` (Attachment::defineOptions(): TRUE).
                let inherit = d
                    .option("inherit_arguments")
                    .is_none_or(rupal_typed_data::php::to_bool);
                Some((id.to_owned(), position, inherit))
            })
            .collect();
        for (id, position, inherit) in attachments {
            let attachment_args = if inherit { args.clone() } else { Vec::new() };
            let built = Box::pin(build_display(ctx, req, &view_id, &id, attachment_args)).await?;
            let Built::Display(b) = built else {
                continue;
            };
            let child = arr(&[
                ("#type", Value::str("view")),
                ("#name", Value::str(&view_id)),
                ("#display_id", Value::str(&id)),
                ("#embed", Value::Bool(false)),
                ("#pre_rendered", Value::Bool(true)),
                ("view_build", Value::Array(b.element)),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        rupal_form::php::list(&["views-element-container"]),
                    )])),
                ),
                ("#theme_wrappers", rupal_form::php::list(&["container"])),
            ]);
            let keys: &[&str] = match position.as_str() {
                "after" => &["#attachment_after"],
                "both" => &["#attachment_before", "#attachment_after"],
                _ => &["#attachment_before"],
            };
            for key in keys {
                let mut list = match element.get(*key) {
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                list.push(Value::Array(child.clone()));
                element.insert(*key, Value::Array(list));
            }
        }
    }
    let hide_empty = view
        .config
        .display(&display_id)
        .and_then(|d| d.option("block_hide_empty").cloned())
        .is_some_and(|v| rupal_typed_data::php::to_bool(&v));
    Ok(Built::Display(Box::new(DisplayBuild {
        element,
        title,
        display_plugin,
        show_admin_links,
        has_rows: !ids.is_empty(),
        hide_empty,
        query: view.last_query.clone(),
    })))
}

/// `BulkForm::getBulkOptions()` of `node_bulk_form`: the `system.action.*`
/// config entities of type `node` (no `selected_actions`), sorted by
/// label like `ConfigEntityBase::sort()` (weight 0).
/// `DisplayLink::render($empty)`: a link to another page display of the
/// view with the exposed input (the request query without the AJAX keys).
/// The summary style element of an argument summary
/// (`ViewsThemeHooks::preprocessViewsViewSummary()` and
/// `preprocessViewsViewSummaryUnformatted()`): each row's link to the
/// display with the row's argument (`$view->getUrl($args)`), its count
/// and, unformatted, the separator. Only page displays have a URL.
async fn summary_element(
    conn: &rupal_database::Connection,
    view: &ViewExecutable,
    index: usize,
    aliases: &crate::handlers::SummaryAliases,
    result: &crate::executable::ViewResult,
    display_plugin: &str,
) -> Result<PhpArray, PageError> {
    if display_plugin != "page" {
        return Err(PageError::NotImplemented(format!(
            "views argument summary on a {display_plugin} display"
        )));
    }
    let a = &view.arguments[index];
    // EntityReferenceArgument::summaryName(): the labels of the users of
    // `uid` (other targets print their ID).
    let mut labels: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if a.item.plugin_id == "entity_target_id" && a.item.real_field == "uid" {
        let ids: Vec<i64> = result
            .rows
            .iter()
            .filter_map(|r| r.value(&aliases.name_alias))
            .filter_map(|v| v.parse().ok())
            .collect();
        if !ids.is_empty() {
            let mut q = conn.select("users_field_data", Some("u"));
            q.fields("u", &["uid", "name"]);
            q.condition(
                "u.uid",
                rupal_database::CondValue::list(ids.iter().copied()),
                "IN",
            );
            q.condition("u.default_langcode", 1, "=");
            for row in conn.execute_select(&q).await.map_err(setup)? {
                let get = |c: &str| {
                    row.columns()
                        .iter()
                        .find(|(k, _)| k == c)
                        .and_then(|(_, v)| v.to_php_string())
                        .unwrap_or_default()
                };
                labels.insert(get("uid"), get("name"));
            }
        }
    }
    let separator = rupal_component::xss::filter_admin(
        &rupal_form::php::to_str(view.style_options.get("separator").unwrap_or(&Value::Null)),
        &rupal_routing::default_filter_protocols(),
    );
    let mut rows = Vec::new();
    for (i, row) in result.rows.iter().enumerate() {
        let label = |id: &str| labels.get(id).cloned();
        let name = a.summary_name(aliases, row, &view.ctx.env, &label);
        let argument = a.summary_argument(aliases, row);
        // getUrl($args): the display's route with the arguments before the
        // summary's and the row's.
        let mut parameters = PhpArray::new();
        for (k, v) in view.ctx.args.iter().take(index).enumerate() {
            parameters.insert(format!("arg_{k}").as_str(), Value::str(v));
        }
        parameters.insert(format!("arg_{index}").as_str(), Value::str(&argument));
        let url = rupal_routing::Url::from_route(
            &format!("view.{}.{}", view.config.id, view.display_id),
            parameters,
            PhpArray::new(),
        );
        let count = row
            .value(&aliases.count_alias)
            .map_or(0, |c| c.parse::<i64>().unwrap_or(0));
        let mut r = arr(&[
            (
                "link",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", Value::str(&name)),
                    ("#url", rupal_theme::values::url_value(&url)),
                ])),
            ),
            ("count", Value::Int(count)),
        ]);
        if i > 0 && view.style == "unformatted_summary" {
            r.insert("separator", rupal_render::markup::markup_value(&separator));
        }
        rows.push(r);
    }
    Ok(crate::style::summary_set(view, rows))
}

/// The `#cache` of a display's output: the `tag` cache plugin (the view
/// config, the list tags of the entity types of the query) with the
/// display's `cache_metadata`; `time` merges its lifespan, other plugins
/// (`none`) are uncacheable.
fn display_cache(
    view_id: &str,
    view: &ViewExecutable,
    cache_metadata: &PhpArray,
    cache_type: &str,
    cache_lifespan: i64,
) -> PhpArray {
    let mut tags = vec![format!("config:views.view.{view_id}")];
    for t in &view.query.entity_tables {
        tags.push(format!("{}_list", t.entity_type));
    }
    let mut cache = arr(&[("tags", rupal_form::php::list(&tags))]);
    if let Some(c) = cache_metadata.get("contexts") {
        cache.insert("contexts", c.clone());
    }
    if let Some(m) = cache_metadata.get("max-age") {
        cache.insert("max-age", m.clone());
    }
    match cache_type {
        "tag" => {}
        // Cache::mergeMaxAges() of the stored max-age and the lifespan.
        "time" if cache_lifespan > 0 => {
            let stored = cache
                .get("max-age")
                .map_or(-1, rupal_typed_data::php::to_int);
            let merged = if stored < 0 {
                cache_lifespan
            } else {
                stored.min(cache_lifespan)
            };
            cache.insert("max-age", Value::Int(merged));
        }
        "time" => {}
        _ => {
            cache.insert("max-age", Value::Int(0));
        }
    }
    cache
}

/// rest's `RestExport` display: `buildResponse()`
/// with `render()` of the `serializer` style and the `data_entity` row.
/// The content type is the request's `_format` (`initDisplay()`: the
/// route allows only the style's formats), the body the serialized
/// entities of the rows, the cacheability the display's `#cache`.
#[allow(clippy::too_many_arguments)]
async fn rest_export(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    view: &ViewExecutable,
    display_id: &str,
    row_plugin: &str,
    rows: &[crate::executable::ResultRow],
    account: rupal_access::Account,
    cache: PhpArray,
) -> Result<ControllerResponse, PageError> {
    use rupal_module_rest::resource::Format;
    if view.style != "serializer" || row_plugin != "data_entity" {
        // `data_field` rows (the `uses_fields` mode) are deferred.
        return Err(PageError::NotImplemented(format!(
            "views rest_export with style {} and row {row_plugin}",
            view.style
        )));
    }
    // RestExport::initDisplay(): the default `json` (or the first of the
    // style's formats), then the request format.
    let configured = view
        .config
        .display(display_id)
        .map(|d| crate::routes::rest_formats(&d))
        .unwrap_or_default();
    let default_format = if configured.iter().any(|f| f == "json") {
        "json".to_owned()
    } else {
        configured.first().cloned().unwrap_or_else(|| "json".into())
    };
    let requested = req
        .query
        .get("_format")
        .and_then(rupal_typed_data::php::to_string)
        .filter(|f| !f.is_empty() && f != "html")
        .unwrap_or(default_format);
    let Some(format) = Format::from_name(&requested) else {
        return Err(PageError::NotImplemented(format!(
            "views rest_export format {requested}"
        )));
    };
    let entity_type = view
        .query
        .entity_tables
        .first()
        .map(|t| t.entity_type.clone())
        .ok_or_else(|| setup("rest_export without a base entity type"))?;
    let public = req
        .services
        .settings
        .public_files()
        .to_string_lossy()
        .into_owned();
    let mut env = rupal_module_jsonapi::controller::env_for(
        &req.services.conn,
        account,
        style::site_url(ctx),
        &public,
    )
    .await
    .map_err(setup)?;
    // DataEntityRow::render(): the row's translation (the `langcode` of
    // the row on a multilingual site).
    let rows: Vec<(i64, Option<String>)> =
        rows.iter().map(|r| (r.id, r.langcode.clone())).collect();
    let body = rupal_module_rest::views::serialize_entities(&mut env, &entity_type, &rows, format)
        .await
        .map_err(|e| match e {
            rupal_module_rest::views::SerializeError::NotPorted(m) => PageError::NotImplemented(m),
            rupal_module_rest::views::SerializeError::Failed(m) => setup(m),
        })?;
    let content_type = rupal_module_rest::views::mime_type(format);
    // RestExport::render(): the output as safe markup; buildResponse()
    // takes the cacheability of the rendered array.
    let element = arr(&[
        ("#markup", rupal_render::markup::markup_value(&body)),
        ("#cache", Value::Array(cache)),
    ]);
    Ok(ControllerResponse::Root {
        status: 200,
        content_type: content_type.to_owned(),
        element: Box::new(rupal_render::Element::from_php(&element)?),
    })
}

/// The loaded nodes of the rows when a field renders through its formatter
/// (`EntityFieldRenderer`, in the content language. An
/// entity field of another entity (through a relationship), a field with
/// `group_rows` off or an unported formatter answers 501.
async fn attach_pages(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    view: &ViewExecutable,
    rows: &mut [render::NodeRow],
) -> Result<(), PageError> {
    use render::EntityFieldKind;
    let mut formatter_fields = Vec::new();
    for f in view
        .fields
        .iter()
        .filter(|f| f.plugin == crate::handlers::FieldPlugin::EntityField)
    {
        match render::entity_field_kind(f) {
            EntityFieldKind::Row => {}
            EntityFieldKind::Formatter => {
                if f.item
                    .options
                    .get("group_rows")
                    .is_some_and(|v| !rupal_typed_data::php::to_bool(v))
                {
                    return Err(PageError::NotImplemented(format!(
                        "views field {}: group_rows off",
                        f.item.id
                    )));
                }
                formatter_fields.push(f);
            }
            EntityFieldKind::Other => {
                return Err(PageError::NotImplemented(format!(
                    "views field {} of {} through {}",
                    f.item.id, f.item.table, f.item.relationship
                )));
            }
        }
    }
    if formatter_fields.is_empty() {
        return Ok(());
    }
    let langcode = ctx.request.language.content.clone();
    let mut loaded: std::collections::HashMap<i64, Arc<rupal_module_node::view::NodePage>> =
        std::collections::HashMap::new();
    // The rows' nodes and the entities they reference load together
    // (`loadMultiple()`).
    let mut nids: Vec<i64> = Vec::new();
    for row in rows.iter() {
        if !nids.contains(&row.nid) {
            nids.push(row.nid);
        }
    }
    let ids: Vec<(i64, Option<&str>)> =
        nids.iter().map(|n| (*n, Some(langcode.as_str()))).collect();
    let mut pages: std::collections::HashMap<i64, rupal_module_node::view::NodePage> = nids
        .iter()
        .copied()
        .zip(rupal_module_node::view::load_entities_in(conn, &ctx.config, "node", &ids).await?)
        .filter_map(|(nid, page)| page.map(|p| (nid, p)))
        .collect();
    for row in rows.iter_mut() {
        if let std::collections::hash_map::Entry::Vacant(slot) = loaded.entry(row.nid) {
            let Some(page) = pages.remove(&row.nid) else {
                continue;
            };
            for f in &formatter_fields {
                let name = match f.item.text("entity_field") {
                    n if n.is_empty() => f.item.field.clone(),
                    n => n,
                };
                let Some(def) = page.fields.iter().find(|d| d.name == name) else {
                    continue;
                };
                let known = render::entity_field_formatter(f, &def.field_type)
                    .is_some_and(|id| rupal_field::formatter::default_settings(&id).is_some());
                if !known || def.field_type == "comment" {
                    return Err(PageError::NotImplemented(format!(
                        "views field {}: formatter of {}",
                        f.item.id, def.field_type
                    )));
                }
            }
            slot.insert(Arc::new(page));
        }
        row.page = loaded.get(&row.nid).cloned();
    }
    Ok(())
}

fn display_link(
    view: &ViewExecutable,
    item: &crate::handlers::HandlerItem,
    query: &PhpArray,
    empty: bool,
) -> Option<PhpArray> {
    let target = item.text("display_id");
    if (empty
        && !item
            .options
            .get("empty")
            .is_some_and(rupal_typed_data::php::to_bool))
        || target.is_empty()
    {
        return None;
    }
    // isPathBasedDisplay().
    view.config
        .display(&target)?
        .option("path")
        .and_then(rupal_typed_data::php::to_string)?;
    let mut query = query.clone();
    query.remove("q");
    if let Some(page) = Some(view.pager.current_page).filter(|p| *p > 0) {
        query.insert("page", Value::Int(i64::try_from(page).unwrap_or(0)));
    }
    for key in [
        "view_name",
        "view_display_id",
        "view_args",
        "view_path",
        "view_dom_id",
        "pager_element",
        "view_base_path",
        "_drupal_ajax",
        "ajax_form",
        "_wrapper_format",
    ] {
        query.remove(key);
    }
    let mut classes = vec![
        "views-display-link".to_owned(),
        format!("views-display-link-{target}"),
    ];
    if target == view.display_id {
        classes.push("is-active".into());
    }
    // getUrl($args, $display_id): the route of the display with the
    // arguments (`arg_<n>`).
    let mut parameters = PhpArray::new();
    for (i, a) in view.ctx.args.iter().enumerate() {
        parameters.insert(format!("arg_{i}").as_str(), Value::str(a));
    }
    let mut options = arr(&[(
        "attributes",
        Value::Array(arr(&[(
            "class",
            rupal_form::php::list(&classes.iter().map(String::as_str).collect::<Vec<_>>()),
        )])),
    )]);
    if !query.is_empty() {
        options.insert("query", Value::Array(query));
    }
    let url = rupal_routing::Url::from_route(
        &format!("view.{}.{target}", view.config.id),
        parameters,
        options,
    );
    Some(arr(&[
        ("#type", Value::str("link")),
        ("#title", Value::str(&item.text("label"))),
        ("#url", rupal_theme::values::url_value(&url)),
    ]))
}

async fn entity_actions(
    storage: &rupal_config::DatabaseStorage<'_>,
    entity_type: &str,
) -> Result<Vec<(String, String)>, rupal_config::ConfigError> {
    let names = storage.list_all("", "system.action.").await?;
    let mut out = Vec::new();
    for (name, data) in storage.read_multiple("", &names).await? {
        let Value::Array(a) = data else { continue };
        if a.get("type").and_then(Value::as_str) != Some(entity_type) {
            continue;
        }
        let id = name.trim_start_matches("system.action.").to_owned();
        let label = a
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_owned();
        out.push((id, label));
    }
    out.sort_by_key(|a| a.1.to_lowercase());
    Ok(out)
}

/// `BulkForm::getBulkOptions()`: the actions of `include_exclude` and
/// `selected_actions` (default: exclude none).
fn bulk_options_filter(
    actions: Vec<(String, String)>,
    options: &PhpArray,
) -> Vec<(String, String)> {
    let selected: Vec<String> = match options.get("selected_actions") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|(_, v)| v)
            .filter_map(rupal_typed_data::php::to_string)
            .collect(),
        _ => Vec::new(),
    };
    let include = options
        .get("include_exclude")
        .and_then(rupal_typed_data::php::to_string)
        .is_some_and(|v| v == "include");
    actions
        .into_iter()
        .filter(|(id, _)| selected.contains(id) == include)
        .collect()
}

impl HtmlController for ViewPageController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "ViewPageController needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { handle(ctx, request).await })
    }
}

/// The configurable field storages of the page config (`field.storage.*`).
fn field_storages(ctx: &PageContext) -> Vec<crate::data::FieldStorage> {
    ctx.config
        .objects
        .iter()
        .filter(|(k, _)| k.starts_with("field.storage."))
        .filter_map(|(_, v)| {
            let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
            let settings = match v.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let entity_type = text("entity_type")?;
            let field_name = text("field_name")?;
            // FieldConfig::isTranslatable(): the field's and the storage's
            // `translatable` (both default TRUE).
            let flag = |a: &PhpArray| {
                a.get("translatable")
                    .is_none_or(rupal_typed_data::php::to_bool)
            };
            let storage_translatable = flag(v);
            let prefix = format!("field.field.{entity_type}.");
            let language_join = storage_translatable
                && ctx.config.objects.iter().any(|(k, f)| {
                    k.starts_with(&prefix)
                        && f.get("field_name").and_then(Value::as_str) == Some(field_name.as_str())
                        && flag(f)
                });
            Some(crate::data::FieldStorage {
                entity_type,
                field_name,
                language_join,
                field_type: text("type")?,
                target_type: settings
                    .get("target_type")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .collect()
}
