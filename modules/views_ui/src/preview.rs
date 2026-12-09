//! The preview of the edit page:
//! `ViewPreviewForm` (`view_preview_form`, the route
//! `entity.view.preview_form`) and `ViewUI::renderPreview()`.
//!
//! "Update preview" rebuilds the form with the preview of the display of
//! the view being edited (the tempstore copy, else the stored config) and
//! the contextual filter values of "Preview with contextual filters"
//! (`/`-separated). With JavaScript the button posts by AJAX and the
//! response replaces `#views-preview-wrapper` (htmx in Rupal's themes);
//! "Auto preview" (`views.settings:ui.always_live_preview`) presses it on
//! page load and after each change of a dialog (`viewsTriggerPreview`).
//! Without JavaScript the form posts to the preview route, a page.
//!
//! Under the preview, `views.settings:ui.show.*` decide the information
//! table: the query (`sql_query.enabled`, the SQL with its arguments quoted
//! like `$connection->quote()` and replaced like `strtr()`), the title and
//! the path (`preview_information`), above or below (`sql_query.where`).
//! Not ported: the performance statistics and the other queries
//! (`performance_statistics`, `additional_queries`), the exposed input of
//! the preview request.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{list, str_of, t, to_str};
use rupal_form::{BuildResult, FormBuilder, FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::ui::{ViewUi, ViewsTempStore};
use crate::{arr, load_view, needs_request, route_url, setup, view_param};

/// The key of the element that the controller replaces with the preview
/// (the form cannot run the view: it has no page context).
const PREVIEW_ARGS: &str = "#rupal_views_preview_args";

/// `views.settings:ui` values of the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSettings {
    /// `ui.show.sql_query.enabled`.
    pub show_query: bool,
    /// `ui.show.sql_query.where` (`above` or `below`).
    pub location: String,
    /// `ui.show.preview_information`.
    pub show_info: bool,
}

impl Default for PreviewSettings {
    fn default() -> Self {
        Self {
            show_query: false,
            location: "above".into(),
            show_info: true,
        }
    }
}

impl PreviewSettings {
    /// The settings of `views.settings` (its `ui` mapping).
    #[must_use]
    pub fn from_config(settings: Option<&PhpArray>) -> Self {
        let ui = settings.and_then(|s| s.get("ui")).and_then(Value::as_array);
        let show = ui.and_then(|u| u.get("show")).and_then(Value::as_array);
        let sql = show
            .and_then(|s| s.get("sql_query"))
            .and_then(Value::as_array);
        let flag =
            |v: Option<&Value>, default: bool| v.map_or(default, rupal_typed_data::php::to_bool);
        Self {
            show_query: flag(sql.and_then(|s| s.get("enabled")), false),
            location: sql
                .and_then(|s| s.get("where"))
                .map_or_else(|| "above".into(), to_str),
            show_info: flag(show.and_then(|s| s.get("preview_information")), true),
        }
    }
}

/// `strtr($query_string, $quoted)` with `$connection->quote()` of each
/// argument (MySQL's quoting, the driver of the reference sites): the query
/// as the preview prints it. Longer placeholders win, like `strtr()`.
#[must_use]
pub fn query_text(sql: &str, args: &rupal_database::Args) -> String {
    let mut quoted: Vec<(String, String)> = args
        .iter()
        .map(|(name, value)| {
            let mut q = String::new();
            rupal_database::placeholder::quote_mysql(value, &mut q);
            let key = if name.starts_with(':') {
                name.clone()
            } else {
                format!(":{name}")
            };
            (key, q)
        })
        .collect();
    quoted.sort_by_key(|q| std::cmp::Reverse(q.0.len()));
    let mut out = String::with_capacity(sql.len());
    let mut rest = sql;
    'outer: while !rest.is_empty() {
        for (k, v) in &quoted {
            if rest.starts_with(k.as_str()) {
                out.push_str(v);
                rest = &rest[k.len()..];
                continue 'outer;
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn strong(text: &str) -> Value {
    Value::Array(arr(&[(
        "data",
        Value::Array(arr(&[
            ("#prefix", Value::str("<strong>")),
            ("#markup", t(text, &[])),
            ("#suffix", Value::str("</strong>")),
        ])),
    )]))
}

fn row(label: &str, content: Value) -> Value {
    let mut r = PhpArray::new();
    r.push(strong(label));
    r.push(Value::Array(arr(&[("data", content)])));
    Value::Array(r)
}

/// What the preview shows of one execution.
#[derive(Debug, Clone, Default)]
pub struct PreviewRun {
    /// The `views_view` element.
    pub element: PhpArray,
    /// `getTitle()`.
    pub title: String,
    /// The SQL and its arguments (`None`: no query ran).
    pub query: Option<(String, rupal_database::Args)>,
    /// The display's URL with the arguments (`getUrl()`), when it has a
    /// path.
    pub path: Option<String>,
}

/// `ViewUI::renderPreview()`'s output: the preview and the information
/// table in the order of `sql_query.where`, or the validation errors'
/// note.
#[must_use]
pub fn preview_output(
    settings: &PreviewSettings,
    run: Option<&PreviewRun>,
    theme: &str,
) -> PhpArray {
    let Some(run) = run else {
        return arr(&[(
            "preview",
            Value::Array(arr(&[(
                "#markup",
                t("Unable to preview due to validation errors.", &[]),
            )])),
        )]);
    };
    let mut rows = PhpArray::new();
    if settings.show_info || settings.show_query {
        match &run.query {
            Some((sql, args)) => {
                if settings.show_query {
                    rows.push(row(
                        "Query",
                        Value::Array(arr(&[
                            ("#prefix", Value::str("<pre>")),
                            ("#plain_text", Value::str(&query_text(sql, args))),
                            ("#suffix", Value::str("</pre>")),
                        ])),
                    ));
                }
                if settings.show_info {
                    let mut tags = PhpArray::new();
                    for tag in rupal_component::xss::HTML_TAGS {
                        tags.push(Value::str(tag));
                    }
                    rows.push(row(
                        "Title",
                        Value::Array(arr(&[
                            ("#markup", Value::str(&run.title)),
                            ("#allowed_tags", Value::Array(tags)),
                        ])),
                    ));
                    let path = match &run.path {
                        // Link::fromTextAndUrl($path->toString(), $path).
                        Some(p) => Value::Array(arr(&[(
                            "#markup",
                            rupal_render::markup::markup_value(&format!(
                                "<a href=\"{0}\">{0}</a>",
                                rupal_component::html::escape(p)
                            )),
                        )])),
                        None => {
                            Value::Array(arr(&[("#markup", t("This display has no path.", &[]))]))
                        }
                    };
                    rows.push(row("Path", path));
                }
            }
            // No query was run: in place of the query (above) or the
            // statistics (below: the rows come after the preview too).
            None => {
                rows.push(row(
                    "Query",
                    Value::Array(arr(&[("#markup", t("No query was run", &[]))])),
                ));
            }
        }
    }
    // Built after the form: the element info defaults of `table` here.
    let mut table = rupal_form::admin_elements::table_element(
        PhpArray::new(),
        rows,
        Value::str(""),
        PhpArray::new(),
        theme,
    );
    table.insert("#prefix", Value::str("<div class=\"views-query-info\">"));
    table.insert("#suffix", Value::str("</div>"));
    let preview = Value::Array(run.element.clone());
    if settings.location == "above" {
        arr(&[("table", Value::Array(table)), ("preview", preview)])
    } else {
        arr(&[("preview", preview), ("table", Value::Array(table))])
    }
}

/// `ViewPreviewForm` (`view_preview_form`): the controls and, after
/// "Update preview", the place of the preview.
#[derive(Debug)]
pub struct ViewPreviewForm {
    /// The view ID.
    pub view_id: String,
    /// The display ID.
    pub display_id: String,
    /// `views.settings:ui.always_live_preview`.
    pub live_preview: bool,
}

#[async_trait]
impl FormInterface for ViewPreviewForm {
    fn form_id(&self) -> String {
        "view_preview_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("view_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "#prefix",
            Value::str("<div id=\"views-preview-wrapper\" class=\"views-preview-wrapper views-admin clearfix\">"),
        );
        form.insert("#suffix", Value::str("</div>"));
        form.insert("#id", Value::str("views-ui-preview-form"));
        // $form_state->disableCache().
        state.no_cache = true;
        let mut controls = arr(&[(
            "#attributes",
            Value::Array(arr(&[("class", list(&["clearfix"]))])),
        )]);
        controls.insert(
            "title",
            Value::Array(arr(&[
                (
                    "#prefix",
                    Value::str("<h2 class=\"view-preview-form__title\">"),
                ),
                ("#markup", t("Preview", &[])),
                ("#suffix", Value::str("</h2>")),
            ])),
        );
        controls.insert(
            "live_preview",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#id", Value::str("edit-displays-live-preview")),
                ("#title", t("Auto preview", &[])),
                ("#default_value", Value::Bool(self.live_preview)),
            ])),
        );
        controls.insert(
            "view_args",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Preview with contextual filters:", &[])),
                (
                    "#description",
                    t(
                        "Separate contextual filter values with a \"/\". For example, %example.",
                        &[("%example", Value::str("40/12/10"))],
                    ),
                ),
                ("#id", Value::str("preview-args")),
            ])),
        );
        form.insert("controls", Value::Array(controls));
        let view_args = state.get_value("view_args").map(to_str).unwrap_or_default();
        let js = state
            .input
            .as_ref()
            .is_some_and(|i| rupal_form::php::truthy(i, "js"));
        let show = state
            .get("show_preview")
            .is_some_and(rupal_typed_data::php::to_bool);
        if show || js {
            let mut args = PhpArray::new();
            if !view_args.is_empty() {
                for a in view_args.split('/') {
                    args.push(Value::str(a));
                }
            }
            form.insert(
                "preview",
                Value::Array(arr(&[
                    ("#weight", Value::Int(110)),
                    ("#theme_wrappers", list(&["container"])),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            ("id", Value::str("views-live-preview")),
                            ("class", list(&["views-live-preview"])),
                        ])),
                    ),
                    (
                        "preview",
                        Value::Array(arr(&[(PREVIEW_ARGS, Value::Array(args))])),
                    ),
                ])),
            );
        }
        let ajax_url = route_url(
            "entity.view.preview_form",
            &[("view", &self.view_id), ("display_id", &self.display_id)],
            &[],
        );
        form.insert(
            "#action",
            Value::str(&format!(
                "/admin/structure/views/view/{}/preview/{}",
                self.view_id, self.display_id
            )),
        );
        form.insert(
            "actions",
            Value::Array(arr(&[
                ("#type", Value::str("actions")),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("id", Value::str("preview-submit-wrapper")),
                        ("class", list(&["preview-submit-wrapper"])),
                    ])),
                ),
                ("#weight", Value::Int(100)),
                (
                    "button",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#value", t("Update preview", &[])),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["arguments-preview"]))])),
                        ),
                        ("#submit", list(&["::submitPreview"])),
                        ("#id", Value::str("preview-submit")),
                        (
                            "#ajax",
                            Value::Array(arr(&[
                                ("url", rupal_theme::values::url_value(&ajax_url)),
                                ("wrapper", Value::str("views-preview-wrapper")),
                                ("event", Value::str("click")),
                                (
                                    "progress",
                                    Value::Array(arr(&[("type", Value::str("fullscreen"))])),
                                ),
                                ("method", Value::str("replaceWith")),
                                ("disable-refocus", Value::Bool(true)),
                            ])),
                        ),
                    ])),
                ),
            ])),
        );
        let cache = rupal_form::php::arr_mut(&mut form, "#cache");
        rupal_form::php::push(
            cache,
            "tags",
            Value::str(&format!("config:views.view.{}", self.view_id)),
        );
        cache.insert("max-age", Value::Int(-1));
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
            "submitForm" => self.submit_form(form, state, ctx).await,
            // ViewPreviewForm::submitPreview().
            "submitPreview" => {
                state.set("show_preview", Value::Bool(true));
                state.rebuild = true;
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (view preview form)"
            ))),
        }
    }
}

/// The arguments of the preview place in a built form, if any.
fn preview_args(form: &PhpArray) -> Option<Vec<String>> {
    let place = form
        .get("preview")
        .and_then(Value::as_array)?
        .get("preview")
        .and_then(Value::as_array)?;
    match place.get(PREVIEW_ARGS) {
        Some(Value::Array(a)) => Some(a.iter().map(|(_, v)| to_str(v)).collect()),
        _ => None,
    }
}

/// `rawurlencode()` of a route parameter (Drupal's `UrlGenerator` keeps
/// `/` only).
fn encode_parameter(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `ViewExecutable::getUrl($args)` of a display with a path, as the preview
/// computes it (before the view runs, so the argument handlers are not set
/// and a missing value is `*`): the route of the path
/// (`PathPluginBase::getRoute()`: a variable per `%` placeholder, then one
/// per further argument of the display) with the arguments in order. A path
/// without placeholders and no arguments is the plain path.
#[must_use]
pub fn display_url(values: &PhpArray, display_id: &str, args: &[String]) -> Option<String> {
    let d = crate::summary::Display::new(values, display_id)?;
    if !d.has_path() {
        return None;
    }
    let path = d.path();
    if path.is_empty() {
        return None;
    }
    // PathPluginBase::getRoute(): a default tab's route is its parent path.
    let menu = d.option("menu").and_then(Value::as_array);
    let tab = d.option("tab_options").and_then(Value::as_array);
    let menu_type = menu.map(|m| str_of(m, "type")).unwrap_or_default();
    let tab_type = tab.map(|t| str_of(t, "type")).unwrap_or_default();
    let mut path = path;
    if menu_type == "default tab"
        && !tab_type.is_empty()
        && tab_type != "none"
        && let Some((parent, _)) = path.rsplit_once('/')
    {
        path = parent.to_owned();
    }
    let placeholders = path.split('/').filter(|s| s.starts_with('%')).count();
    if args.is_empty() && placeholders == 0 {
        return Some(format!("/{path}"));
    }
    let total = d.handlers("argument").len();
    let mut values = args.iter();
    let mut next = || values.next().map_or_else(|| "*".to_owned(), Clone::clone);
    let mut parts: Vec<String> = Vec::new();
    for segment in path.split('/') {
        if segment.starts_with('%') {
            parts.push(encode_parameter(&next()));
        } else {
            parts.push(segment.to_owned());
        }
    }
    for _ in placeholders..total {
        parts.push(encode_parameter(&next()));
    }
    Some(format!("/{}", parts.join("/")))
}

/// Runs the preview of `view`'s display (validation first, like
/// `renderPreview()`): the output element; the validation errors go to
/// the messenger.
///
/// # Errors
///
/// What `rupal_module_views::controller::preview()` gives.
pub async fn render_preview(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    messenger: &Arc<dyn rupal_form::Messenger>,
    view: &ViewUi,
    display_id: &str,
    args: Vec<String>,
) -> Result<PhpArray, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
    let settings = match storage.read("", "views.settings").await.map_err(setup)? {
        Some(Value::Array(s)) => PreviewSettings::from_config(Some(&s)),
        _ => PreviewSettings::default(),
    };
    let values = view.config_values();
    // ViewExecutable::validate(): every display.
    let ids: Vec<String> = match values.get("display") {
        Some(Value::Array(d)) => d.iter().map(|(k, _)| rupal_form::php::key_str(k)).collect(),
        _ => Vec::new(),
    };
    let errors: Vec<String> = ids
        .iter()
        .flat_map(|id| crate::edit::validate_display(&values, id))
        .collect();
    if !errors.is_empty() {
        for e in &errors {
            messenger.add_message(Value::str(e), "error");
        }
        return Ok(preview_output(&settings, None, &ctx.theme));
    }
    if crate::summary::Display::new(&values, display_id).is_none() {
        return Ok(arr(&[(
            "#markup",
            t(
                "Invalid display id @display",
                &[("@display", Value::str(display_id))],
            ),
        )]));
    }
    let path = display_url(&values, display_id, &args);
    let built =
        rupal_module_views::controller::preview(ctx, request, values, display_id, args).await?;
    let run = PreviewRun {
        element: built.element,
        title: built.title,
        query: built.query,
        path,
    };
    Ok(preview_output(&settings, Some(&run), &ctx.theme))
}

/// Puts the preview into a built preview form, when it has the place.
///
/// # Errors
///
/// As [`render_preview`].
pub async fn fill_preview(
    form: &mut PhpArray,
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    messenger: &Arc<dyn rupal_form::Messenger>,
    view: &ViewUi,
    display_id: &str,
) -> Result<(), PageError> {
    let Some(args) = preview_args(form) else {
        return Ok(());
    };
    let output = render_preview(ctx, request, messenger, view, display_id, args).await?;
    if let Some(Value::Array(place)) = form.get_mut("preview") {
        place.insert("preview", Value::Array(output));
    }
    Ok(())
}

/// `entity_form.view.preview` (`entity.view.preview_form`): the preview
/// form, rebuilt with the preview after "Update preview".
#[plugin(Controller, id = "entity_form.view.preview", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.view.preview"),
})]
#[derive(Debug)]
pub struct ViewPreviewController;

impl CreatePlugin<Controller> for ViewPreviewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewPreviewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            let config = load_view(&request.services.conn, &id)
                .await?
                .ok_or(PageError::NotFound)?;
            let store = ViewsTempStore::for_request(&request.services, ctx.account.uid);
            let view = store.load(config).await.map_err(setup)?;
            let display_id = ctx
                .request
                .raw_parameter("display_id")
                .filter(|s| !s.is_empty())
                .map_or_else(|| "default".to_owned(), str::to_owned);
            let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
            let live_preview = match storage.read("", "views.settings").await.map_err(setup)? {
                Some(Value::Array(s)) => s
                    .get("ui")
                    .and_then(Value::as_array)
                    .and_then(|u| u.get("always_live_preview"))
                    .is_none_or(rupal_typed_data::php::to_bool),
                _ => true,
            };
            let form = ViewPreviewForm {
                view_id: id.clone(),
                display_id: display_id.clone(),
                live_preview,
            };
            let fctx = crate::form_context(ctx, request).await?;
            let messenger = Arc::clone(&fctx.messenger);
            let mut builder = FormBuilder::new(fctx);
            let mut built = match builder
                .get_form(&form, Vec::new())
                .await
                .map_err(|e| setup(format!("form: {e}")))?
            {
                BuildResult::Form(f) => f,
                BuildResult::Response(r) => return Ok(crate::edit::response(r)),
            };
            fill_preview(&mut built, ctx, request, &messenger, &view, &display_id).await?;
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&built)?,
                title: Some(Value::str(&str_of(&view.storage, "label"))),
                parameters: Vec::new(),
            })))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn query_text_quotes_like_pdo_and_strtr() {
        let mut args = rupal_database::Args::new();
        args.add(":a_1", rupal_database::Value::Int(1));
        args.add(":a_10", rupal_database::Value::Str("it's".into()));
        let sql = "WHERE x = :a_1 AND y = :a_10";
        assert_eq!(query_text(sql, &args), "WHERE x = '1' AND y = 'it\\'s'");
    }

    #[test]
    fn display_url_fills_the_route_variables() {
        let view = arr(&[(
            "display",
            Value::Array(arr(&[(
                "page_1",
                Value::Array(arr(&[
                    ("display_plugin", Value::str("page")),
                    (
                        "display_options",
                        Value::Array(arr(&[("path", Value::str("a/%/b"))])),
                    ),
                ])),
            )])),
        )]);
        // One placeholder and no argument handler: the second value is
        // not in the route.
        assert_eq!(
            display_url(&view, "page_1", &["1+2".into(), "2".into()]),
            Some("/a/1%2B2/b".into())
        );
        assert_eq!(display_url(&view, "page_1", &[]), Some("/a/%2A/b".into()));
    }
}
