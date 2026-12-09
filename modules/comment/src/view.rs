//! The comment display: the `comment_default`
//! formatter (`CommentDefaultFormatter::viewElements()`), the comment view
//! builder (`CommentViewBuilder`, threaded indentation), the lazy builders
//! of `CommentLazyBuilders` (`renderLinks`, `renderForm`), the comment
//! links of the host node (`CommentLinkBuilder::buildCommentedEntityLinks()`,
//! `hook_node_links_alter()`) and the preprocess of the `comment` and
//! `field__comment` theme hooks.
//!
//! The node view builder is synchronous: it adds the comment field as the
//! `#lazy_builder` [`COMMENT_FIELD_VIEW`] (no cache keys, rendered in place) and this crate builds it with the database.

use std::sync::Arc;

use rupal_database::{Connection, Value as DbValue};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, text};
use rupal_field::definitions::field_definitions;
use rupal_field::entity_view::{
    ExtraField, FieldDisplayDefault, FieldViewInfo, collect_render_display, field_view,
};
use rupal_field::formatter::{FormatterContext, NoEntities};
use rupal_module_node::view::{
    COMMENT_FIELD_VIEW, RENDER_LINKS as NODE_RENDER_LINKS, UserInfo, account_object, format_date,
};
use rupal_page::hooks::{RenderSetup, RenderSetupArgs, RequestCallbacks, RequestCallbacksArgs};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{ClassName, PhpArray, PhpObject, Value};
use rupal_render::{Element, RenderError};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

use crate::item::CommentingStatus;
use crate::{arr, list, setup};

/// `comment.lazy_builders:renderLinks` (comment ID, view mode, langcode,
/// in preview).
pub const RENDER_LINKS: &str = "comment.lazy_builders:renderLinks";
/// `comment.lazy_builders:renderForm` (host entity type, ID, field name,
/// comment type).
pub const RENDER_FORM: &str = "comment.lazy_builders:renderForm";
/// The class of comment objects in render arrays.
pub const COMMENT_CLASS: &str = "Drupal\\comment\\Entity\\Comment";
/// The precomputed template variables of a comment element
/// (`CommentThemeHooks::preprocessComment()` needs the database and the
/// renderer, which a preprocess callback does not have).
const VARS: &str = "#rupal_comment_variables";
const PRE_RENDER_LINKS: &str = rupal_module_node::theme::PRE_RENDER_LINKS;

rupal_theme::register_extension_theme!(module "comment", registration);

/// What the comment module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("comment")
                .render_element("elements")
                .initial_preprocess("Drupal\\comment\\Hook\\CommentThemeHooks:preprocessComment"),
            ThemeHookDef::new("field__comment").base_hook("field"),
        ],
        preprocess: vec!["preprocess_field".into()],
        registry_alter: None,
    }
}

fn page_err(name: &str, e: &PageError) -> RenderError {
    RenderError::Callback {
        name: name.to_owned(),
        message: match e.not_implemented() {
            Some(reason) => format!("{}{reason}", rupal_page::error::NOT_IMPLEMENTED_MARK),
            None => e.to_string(),
        },
    }
}

fn arg(args: &[Value], i: usize) -> String {
    args.get(i)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(Value::Bool(b)) => i64::from(*b),
        Some(other) => rupal_typed_data::php::to_int(other),
        None => 0,
    }
}

fn db_int(e: &ContentEntity, field: &str, prop: &str) -> i64 {
    e.get_value(field, prop)
        .and_then(DbValue::as_i64)
        .unwrap_or(0)
}

/// Registers the lazy builders of the comment display for the request
/// (after the node module: it wraps the node links builder).
#[rupal_hook::hook(RequestCallbacks, order = last)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    if !args.ctx.module_exists("comment") {
        return;
    }
    let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
    args.callbacks.lazy_builder(COMMENT_FIELD_VIEW, move |a| {
        let (ctx, request) = (Arc::clone(&ctx), Arc::clone(&request));
        Box::pin(async move {
            let php = field_element(&ctx, &request, &a)
                .await
                .map_err(|e| page_err(COMMENT_FIELD_VIEW, &e))?;
            Element::from_php(&php)
        })
    });
    let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
    args.callbacks.lazy_builder(RENDER_LINKS, move |a| {
        let (ctx, request) = (Arc::clone(&ctx), Arc::clone(&request));
        Box::pin(async move {
            let php = render_links(&ctx, &request, &a)
                .await
                .map_err(|e| page_err(RENDER_LINKS, &e))?;
            Element::from_php(&php)
        })
    });
    let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
    args.callbacks.lazy_builder(RENDER_FORM, move |a| {
        let (ctx, request) = (Arc::clone(&ctx), Arc::clone(&request));
        Box::pin(async move {
            render_form(&ctx, &request, &a)
                .await
                .map_err(|e| page_err(RENDER_FORM, &e))
        })
    });
    // hook_node_links_alter(): the comment links of the host node.
    if let Some(inner) = args.callbacks.lazy_builder_callback(NODE_RENDER_LINKS) {
        let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
        args.callbacks.lazy_builder(NODE_RENDER_LINKS, move |a| {
            let (ctx, request, inner) =
                (Arc::clone(&ctx), Arc::clone(&request), Arc::clone(&inner));
            Box::pin(async move {
                let built = inner(a.clone()).await?;
                let mut php = built.to_php();
                let links = node_links(&ctx, &request, &a)
                    .await
                    .map_err(|e| page_err(NODE_RENDER_LINKS, &e))?;
                for (k, v) in links.iter() {
                    php.insert(k.clone(), v.clone());
                }
                Element::from_php(&php)
            })
        });
    }
}

/// Registers the preprocess callbacks of the comment theme hooks.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    args.preprocess.register(
        "Drupal\\comment\\Hook\\CommentThemeHooks:preprocessComment",
        |v, _| preprocess_comment(v),
    );
    args.preprocess
        .register("comment_preprocess_field", |v, _| preprocess_field(v));
}

/// `CommentThemeHooks::preprocessComment()`: the variables computed by
/// [`comment_element`], the children as `content`, the attributes.
pub fn preprocess_comment(v: &mut PhpArray) {
    let Some(Value::Array(elements)) = v.get("elements").cloned() else {
        return;
    };
    if let Some(Value::Array(vars)) = elements.get(VARS) {
        for (k, val) in vars.iter() {
            v.insert(k.clone(), val.clone());
        }
    }
    let mut content = match v.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    for (k, child) in elements.iter() {
        if !k.to_php_string().starts_with(b"#") {
            content.insert(k.clone(), child.clone());
        }
    }
    v.insert("content", Value::Array(content));
    let mut attrs = match v.get("attributes") {
        Some(Value::Array(a)) => a.clone(),
        Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
        None => PhpArray::new(),
    };
    let cid = elements
        .get(VARS)
        .and_then(|vars| vars.get("author_id"))
        .cloned()
        .unwrap_or(Value::Null);
    attrs.insert("data-comment-user-id", cid);
    let id = elements
        .get(VARS)
        .and_then(|vars| vars.get("#cid"))
        .cloned()
        .unwrap_or(Value::Null);
    attrs.insert(
        "id",
        Value::str(&format!("comment-{}", rupal_form::php::to_str(&id))),
    );
    v.insert("attributes", Value::Array(attrs));
}

/// `CommentThemeHooks::preprocessField()` for comment fields.
pub fn preprocess_field(v: &mut PhpArray) {
    let Some(Value::Array(element)) = v.get("element").cloned() else {
        return;
    };
    if element.get("#field_type").and_then(Value::as_str) != Some("comment") {
        return;
    }
    let Some(Value::Array(first)) = element.get(0i64) else {
        return;
    };
    for (var, key) in [
        ("comment_display_mode", "#comment_display_mode"),
        ("comment_type", "#comment_type"),
    ] {
        v.insert(var, first.get(key).cloned().unwrap_or(Value::Null));
    }
    for name in ["comments", "comment_form"] {
        v.insert(
            name,
            first
                .get(name)
                .cloned()
                .unwrap_or_else(|| Value::Array(PhpArray::new())),
        );
    }
}

async fn storage<'a>(
    conn: &'a Connection,
    entity_type: &str,
) -> Result<SqlContentEntityStorage<'a>, PageError> {
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| setup(format!("no {entity_type} entity type")))?;
    SqlContentEntityStorage::new(conn, t).await.map_err(setup)
}

/// `$host->get($field_name)->status` (the field default without an item).
fn host_status(ctx: &PageContext, host: &ContentEntity, field_name: &str) -> CommentingStatus {
    CommentingStatus::from_int(rupal_module_node::view::comment_status(
        ctx, host, field_name,
    ))
}

fn field_settings(ctx: &PageContext, bundle: &str, field_name: &str) -> PhpArray {
    match ctx.config.value(
        &format!("field.field.node.{bundle}.{field_name}"),
        &["settings"],
    ) {
        Some(Value::Array(s)) => s.clone(),
        _ => PhpArray::new(),
    }
}

fn comment_type(ctx: &PageContext, entity_type: &str, field_name: &str) -> String {
    ctx.config
        .string(
            &format!("field.storage.{entity_type}.{field_name}"),
            &["settings", "comment_type"],
        )
        .unwrap_or_else(|| "comment".into())
}

/// `comment_entity_statistics.comment_count` of a host field.
async fn comment_count(
    conn: &Connection,
    entity_type: &str,
    entity_id: i64,
    field_name: &str,
) -> Result<i64, PageError> {
    Ok(conn
        .fetch_field(
            "SELECT [comment_count] FROM {comment_entity_statistics} WHERE [entity_id] = :id AND [entity_type] = :type AND [field_name] = :field",
            &rupal_database::args![":id" => entity_id, ":type" => entity_type, ":field" => field_name],
        )
        .await
        .map_err(setup)?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

/// `CommentDefaultFormatter::view()` for a host node: the `field` element
/// (or nothing) of a comment field with open or closed comments.
async fn field_element(
    ctx: &Arc<PageContext>,
    request: &Arc<ControllerRequest>,
    args: &[Value],
) -> Result<PhpArray, PageError> {
    let (entity_type, field_name, view_mode) = (arg(args, 0), arg(args, 2), arg(args, 3));
    let nid = arg(args, 1).parse::<i64>().unwrap_or(0);
    if entity_type != "node" {
        return Err(PageError::NotImplemented(format!(
            "comments on {entity_type} entities"
        )));
    }
    let conn = &request.services.conn;
    let Some(page) = rupal_module_node::view::load(conn, &ctx.config, nid).await? else {
        return Ok(PhpArray::new());
    };
    let host = &page.node;
    let status = host_status(ctx, host, &field_name);
    let display = rupal_module_node::view::render_display(ctx, &page, &view_mode);
    let (Some(c), Some(def)) = (
        display.component(&field_name),
        page.fields.iter().find(|f| f.name == field_name),
    ) else {
        return Ok(PhpArray::new());
    };
    // viewElements().
    if status == CommentingStatus::Hidden
        || matches!(view_mode.as_str(), "search_result" | "search_index")
    {
        return Ok(PhpArray::new());
    }
    let bundle = host.bundle();
    let settings = field_settings(ctx, &bundle, &field_name);
    let account = &ctx.account;
    let mut contexts = vec!["user.permissions"];
    let mut output = PhpArray::new();
    if account.has_permission("access comments") || account.has_permission("administer comments") {
        let mut comments = PhpArray::new();
        let count = comment_count(conn, &entity_type, nid, &field_name).await?;
        if count > 0 || account.has_permission("administer comments") {
            let mode = int(settings.get("default_mode"));
            let per_page = int(settings.get("per_page"));
            let pager_id = int(c.settings.get("pager_id"));
            let cids = load_thread(
                ctx,
                conn,
                &entity_type,
                nid,
                &field_name,
                mode,
                per_page,
                pager_id,
            )
            .await?;
            if !cids.is_empty() {
                let comment_view_mode = c
                    .settings
                    .get("view_mode")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_else(|| "default".into());
                let built = view_multiple(ctx, request, &cids, &comment_view_mode).await?;
                comments = built;
                let mut pager = arr(&[
                    ("#type", Value::str("pager")),
                    ("#route_name", Value::str(&ctx.request.route)),
                ]);
                let mut params = PhpArray::new();
                for (k, v) in &ctx.request.raw_parameters {
                    params.insert(k.as_str(), Value::str(v));
                }
                pager.insert("#route_parameters", Value::Array(params));
                if pager_id != 0 {
                    pager.insert("#element", Value::Int(pager_id));
                }
                comments.insert("pager", Value::Array(pager));
            }
        }
        output.insert("comments", Value::Array(comments));
    }
    if status == CommentingStatus::Open
        && int(settings.get("form_location")) == 1
        && view_mode != "print"
    {
        contexts.push("user.roles");
        if account.has_permission("post comments") {
            let mut lazy_args = PhpArray::new();
            lazy_args.push(Value::str(&entity_type));
            lazy_args.push(Value::str(&nid.to_string()));
            lazy_args.push(Value::str(&field_name));
            lazy_args.push(Value::str(&comment_type(ctx, &entity_type, &field_name)));
            let mut lazy = PhpArray::new();
            lazy.push(Value::str(RENDER_FORM));
            lazy.push(Value::Array(lazy_args));
            output.insert(
                "comment_form",
                Value::Array(arr(&[
                    ("#lazy_builder", Value::Array(lazy)),
                    ("#create_placeholder", Value::Bool(true)),
                ])),
            );
        }
    }
    // `$output + [...]`.
    output.insert(
        "#comment_type",
        Value::str(&comment_type(ctx, &entity_type, &field_name)),
    );
    output.insert(
        "#comment_display_mode",
        settings
            .get("default_mode")
            .cloned()
            .unwrap_or(Value::Int(1)),
    );
    for k in ["comments", "comment_form"] {
        if !output.contains_key(k) {
            output.insert(k, Value::Array(PhpArray::new()));
        }
    }
    let object = rupal_module_node::view::node_object(ctx, &page);
    let langcode = host.langcode();
    let info = FieldViewInfo {
        label: def.label.as_deref().unwrap_or_default(),
        field_type: &def.field_type,
        translatable: def.translatable,
        multiple: def.storage.cardinality != 1,
        entity_type: "node",
        bundle: &bundle,
        object: &object,
        langcode: &langcode,
        view_mode: &view_mode,
    };
    let mut elements = PhpArray::new();
    elements.insert(0i64, Value::Array(output));
    let mut cache = PhpArray::new();
    cache.insert("contexts", list(&contexts));
    elements.insert("#cache", Value::Array(cache));
    let mut element = rupal_field::entity_view::field_wrapper(c, &info, elements);
    element.insert("#weight", c.weight.clone());
    Ok(element)
}

/// `CommentStorage::loadThread()`: the comment IDs of one page.
#[allow(clippy::too_many_arguments)]
async fn load_thread(
    ctx: &PageContext,
    conn: &Connection,
    entity_type: &str,
    entity_id: i64,
    field_name: &str,
    mode: i64,
    per_page: i64,
    pager_id: i64,
) -> Result<Vec<i64>, PageError> {
    let admin = ctx.account.has_permission("administer comments");
    let status = if admin { "" } else { " AND [c].[status] = 1" };
    let base = format!(
        "FROM {{comment_field_data}} [c] WHERE [c].[entity_id] = :id AND [c].[entity_type] = :type AND [c].[field_name] = :field AND [c].[default_langcode] = 1{status}"
    );
    let a =
        rupal_database::args![":id" => entity_id, ":type" => entity_type, ":field" => field_name];
    let order = if mode == 0 {
        "ORDER BY [c].[cid] ASC"
    } else {
        "ORDER BY SUBSTRING([c].[thread], 1, (LENGTH([c].[thread]) - 1)) ASC"
    };
    let mut limit = String::new();
    if per_page > 0 {
        let total = conn
            .fetch_field(&format!("SELECT COUNT(*) {base}"), &a)
            .await
            .map_err(setup)?
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let pager = ctx.pager.create_pager(
            u64::try_from(total).unwrap_or(0),
            u64::try_from(per_page).unwrap_or(0),
            usize::try_from(pager_id).unwrap_or(0),
        );
        limit = format!(
            " LIMIT {per_page} OFFSET {}",
            pager.current_page * per_page.unsigned_abs()
        );
    }
    let rows = conn
        .fetch_all(&format!("SELECT [c].[cid] {base} {order}{limit}"), &a)
        .await
        .map_err(setup)?;
    Ok(rows
        .iter()
        .filter_map(|r| r.get("cid").and_then(DbValue::as_i64))
        .collect())
}

/// A user for `#account`.
async fn load_user(conn: &Connection, uid: i64) -> Result<Option<UserInfo>, PageError> {
    let row = conn
        .fetch_all(
            "SELECT [uid], [name], [status] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(setup)?
        .into_iter()
        .next();
    Ok(row.map(|r| UserInfo {
        uid,
        name: r
            .get("name")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default(),
        active: r.get("status").and_then(DbValue::as_i64) == Some(1),
    }))
}

/// `Comment::getOwner()` as a `#account` object: the author's account, or
/// the anonymous user with the comment's author name.
async fn owner_object(
    ctx: &PageContext,
    conn: &Connection,
    comment: &ContentEntity,
) -> Result<(Value, i64), PageError> {
    let uid = db_int(comment, "uid", "target_id");
    let user = if uid > 0 {
        load_user(conn, uid).await?
    } else {
        None
    };
    let user = user.unwrap_or_else(|| UserInfo {
        uid: 0,
        name: text(comment, "name", "value"),
        active: false,
    });
    let profile_access = (user.uid > 0 && ctx.account.uid == u64::try_from(user.uid).unwrap_or(0))
        || (user.active && ctx.account.has_permission("access user profiles"));
    Ok((account_object(&user, profile_access), uid))
}

fn username(account: Value) -> Value {
    Value::Array(arr(&[
        ("#theme", Value::str("username")),
        ("#account", account),
    ]))
}

/// `Comment::permalink()` with the attributes of a title link.
fn permalink_link(cid: i64, title: Value, title_attributes: bool) -> Value {
    let mut params = PhpArray::new();
    params.insert("comment", Value::Int(cid));
    let mut options = arr(&[
        ("fragment", Value::str(&format!("comment-{cid}"))),
        ("language", Value::str("en")),
    ]);
    if title_attributes {
        options.insert(
            "attributes",
            Value::Array(arr(&[
                ("class", list(&["permalink"])),
                ("rel", Value::str("bookmark")),
            ])),
        );
    }
    let url = rupal_routing::Url::from_route("entity.comment.canonical", params, options);
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", title),
        ("#url", rupal_theme::values::url_value(&url)),
    ]))
}

/// A translated string with render array placeholders: the pieces in
/// order (`t('Submitted by @username on @datetime', ...)` with rendered
/// values is the same markup).
fn pieces(parts: Vec<Value>) -> Value {
    let mut a = PhpArray::new();
    for p in parts {
        a.push(match p {
            Value::String(s) => Value::Array(arr(&[(
                "#markup",
                rupal_render::markup::markup_value(&String::from_utf8_lossy(&s)),
            )])),
            other => other,
        });
    }
    Value::Array(a)
}

fn plain(s: &str) -> Value {
    Value::Array(arr(&[("#plain_text", Value::str(s))]))
}

/// `CommentViewBuilder::viewMultiple()` + `buildComponents()` +
/// `alterBuild()` for the comments of one host page.
pub(crate) async fn view_multiple(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    cids: &[i64],
    view_mode: &str,
) -> Result<PhpArray, PageError> {
    let conn = &request.services.conn;
    let storage = storage(conn, "comment").await?;
    let mut comments = Vec::new();
    for cid in cids {
        if let Some(c) = storage.load_entity(*cid).await.map_err(setup)? {
            comments.push(c);
        }
    }
    let mut build = PhpArray::new();
    build.insert("#sorted", Value::Bool(true));
    let mut current_indent: i64 = 0;
    let mut threaded_last = false;
    let mut last_key = None;
    for (weight, comment) in comments.iter().enumerate() {
        let cid = comment.id().unwrap_or(0);
        let mut el = comment_element(ctx, request, comment, view_mode).await?;
        let threaded = matches!(el.get("#comment_threaded"), Some(Value::Bool(true)));
        threaded_last = threaded;
        let mut prefix = String::new();
        if threaded {
            let thread = text(comment, "thread", "value");
            let indent = i64::try_from(thread.split('.').count()).unwrap_or(1) - 1;
            let ci = if indent > current_indent {
                current_indent += 1;
                1
            } else {
                let d = indent - current_indent;
                current_indent = indent;
                d
            };
            prefix = if ci <= 0 {
                "</div>".repeat(usize::try_from(ci.unsigned_abs()).unwrap_or(0))
            } else {
                "\n<div class=\"indented\">".to_owned()
            };
            el.insert("#comment_indent", Value::Int(ci));
        }
        el.insert("#prefix", rupal_render::markup::markup_value(&prefix));
        el.insert("#weight", Value::Int(i64::try_from(weight).unwrap_or(0)));
        build.insert(cid, Value::Array(el));
        last_key = Some(cid);
    }
    if threaded_last
        && current_indent > 0
        && let Some(k) = last_key
        && let Some(Value::Array(el)) = build.get_mut(k)
    {
        el.insert("#comment_indent_final", Value::Int(current_indent));
        el.insert(
            "#suffix",
            rupal_render::markup::markup_value(
                &"</div>".repeat(usize::try_from(current_indent).unwrap_or(0)),
            ),
        );
    }
    Ok(build)
}

/// The comment object of templates (`comment.owner.anonymous`).
fn comment_object(comment: &ContentEntity, owner_uid: i64) -> Value {
    let cid = comment.id().map(|c| c.to_string()).unwrap_or_default();
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&cid));
    methods.insert("bundle", Value::str(&comment.bundle()));
    methods.insert("getEntityTypeId", Value::str("comment"));
    methods.insert(
        "isPublished",
        Value::Bool(db_int(comment, "status", "value") == 1),
    );
    methods.insert("getOwnerId", Value::str(&owner_uid.to_string()));
    let mut props = PhpArray::new();
    props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
    props.insert(
        "owner",
        Value::Array(arr(&[("anonymous", Value::Bool(owner_uid == 0))])),
    );
    Value::Object(PhpObject {
        class: ClassName::new(COMMENT_CLASS),
        props,
    })
}

/// `CommentViewBuilder` for one comment: the build defaults, the
/// components (`comment_body`, links), contextual links and the
/// variables of `preprocessComment()`.
pub(crate) async fn comment_element(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    comment: &ContentEntity,
    view_mode: &str,
) -> Result<PhpArray, PageError> {
    comment_build(ctx, request, comment, view_mode, false).await
}

/// `CommentViewBuilder::view($comment)` of the comment that
/// `CommentForm::preview()` built (`$comment->in_preview = TRUE`): no ID,
/// so no cache keys and no contextual links; the links lazy builder gets
/// `$is_in_preview` (no links); the permalink and the title link to the
/// front page, the status is `preview`; no indentation (`alterBuild()`).
pub(crate) async fn preview_element(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    comment: &ContentEntity,
) -> Result<PhpArray, PageError> {
    comment_build(ctx, request, comment, "full", true).await
}

/// A link to `<front>` (the preview's permalink and title).
fn front_link(title: Value) -> Value {
    let url = rupal_routing::Url::from_route("<front>", PhpArray::new(), PhpArray::new());
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", title),
        ("#url", rupal_theme::values::url_value(&url)),
    ]))
}

async fn comment_build(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    comment: &ContentEntity,
    view_mode: &str,
    in_preview: bool,
) -> Result<PhpArray, PageError> {
    let conn = &request.services.conn;
    let cid = comment.id().unwrap_or(0);
    // `$entity->id()` as the cache tag and the attributes print it (NULL:
    // an empty string).
    let cid_text = comment.id().map(|c| c.to_string()).unwrap_or_default();
    let bundle = comment.bundle();
    let host_type = text(comment, "entity_type", "value");
    let host_id = db_int(comment, "entity_id", "target_id");
    let field_name = text(comment, "field_name", "value");
    let host_page = if host_type == "node" {
        rupal_module_node::view::load(conn, &ctx.config, host_id).await?
    } else {
        None
    };
    let host_bundle = host_page
        .as_ref()
        .map(|p| p.node.bundle())
        .unwrap_or_default();
    let threaded = host_page.is_none()
        || int(field_settings(ctx, &host_bundle, &field_name).get("default_mode")) == 1;
    let langcode = comment.langcode();
    // getBuildDefaults().
    let mut cache = PhpArray::new();
    cache.insert(
        "tags",
        list(&["comment_view", &format!("comment:{cid_text}")]),
    );
    cache.insert("contexts", Value::Array(PhpArray::new()));
    cache.insert("max-age", Value::Int(-1));
    if !threaded && comment.id().is_some() {
        cache.insert(
            "keys",
            list(&["entity_view", "comment", &cid.to_string(), view_mode]),
        );
        cache.insert("bin", Value::str("render"));
    }
    let (owner, owner_uid) = owner_object(ctx, conn, comment).await?;
    let mut el = PhpArray::new();
    el.insert("#comment", comment_object(comment, owner_uid));
    el.insert("#view_mode", Value::str(view_mode));
    el.insert("#cache", Value::Array(cache));
    el.insert("#comment_threaded", Value::Bool(threaded));
    el.insert(
        "#theme",
        Value::str(&format!("comment__{field_name}__{host_bundle}")),
    );
    // alterBuild(): contextual links (none for a new comment).
    if comment.id().is_some() {
        let mut params = PhpArray::new();
        params.insert("comment", Value::Int(cid));
        let mut metadata = PhpArray::new();
        metadata.insert("changed", Value::str(&text(comment, "changed", "value")));
        let mut contextual = PhpArray::new();
        contextual.insert(
            "comment",
            Value::Array(arr(&[
                ("route_parameters", Value::Array(params)),
                ("metadata", Value::Array(metadata)),
            ])),
        );
        el.insert("#contextual_links", Value::Array(contextual));
    }
    // buildComponents(): the display's fields and the links.
    let set = field_set(ctx)?;
    let fields = field_definitions("comment", &bundle, &set).map_err(setup)?;
    let defaults: Vec<FieldDisplayDefault> = fields
        .iter()
        .map(|f| FieldDisplayDefault {
            name: f.name.clone(),
            configurable: true,
            options: PhpArray::new(),
        })
        .collect();
    let extra = [ExtraField {
        name: "links".into(),
        weight: 100,
        visible: true,
    }];
    let display = collect_render_display(
        |n| ctx.config.get(n),
        "comment",
        &bundle,
        view_mode,
        &defaults,
        &extra,
    );
    let object = comment_object(comment, owner_uid);
    for c in &display.components {
        if c.name == "links" {
            continue;
        }
        let Some(def) = fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        if c.formatter.is_none() {
            continue;
        }
        let items = rupal_module_node::view::items(comment, &c.name);
        let info = FieldViewInfo {
            label: def.label.as_deref().unwrap_or_default(),
            field_type: &def.field_type,
            translatable: def.translatable,
            multiple: def.storage.cardinality != 1,
            entity_type: "comment",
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
            env: &NoEntities,
        };
        let mut element = field_view(c, &info, fctx, &items)
            .map_err(|e| PageError::NotImplemented(e.to_string()))?;
        if !element.is_empty() {
            element.insert("#weight", c.weight.clone());
        }
        el.insert(c.name.as_str(), Value::Array(element));
    }
    if let Some(links) = display.component("links") {
        let mut a = PhpArray::new();
        a.push(Value::str(&cid_text));
        a.push(Value::str(view_mode));
        a.push(Value::str(&langcode));
        a.push(Value::Bool(in_preview));
        let mut lazy = PhpArray::new();
        lazy.push(Value::str(RENDER_LINKS));
        lazy.push(Value::Array(a));
        el.insert(
            "links",
            Value::Array(arr(&[
                ("#lazy_builder", Value::Array(lazy)),
                ("#create_placeholder", Value::Bool(true)),
                ("#weight", links.weight.clone()),
            ])),
        );
    }
    let mut attached = PhpArray::new();
    attached.insert("library", list(&["comment/drupal.comment-by-viewer"]));
    el.insert("#attached", Value::Array(attached));

    // preprocessComment().
    let mut vars = PhpArray::new();
    vars.insert("#cid", comment.id().map_or(Value::Null, Value::Int));
    // Templates read `comment.owner.anonymous` (`getOwner()->isAnonymous()`).
    vars.insert(
        "comment",
        Value::Array(arr(&[
            ("id", Value::str(&cid_text)),
            (
                "owner",
                Value::Array(arr(&[("anonymous", Value::Bool(owner_uid == 0))])),
            ),
        ])),
    );
    if let Some(p) = &host_page {
        vars.insert(
            "commented_entity",
            rupal_module_node::view::node_object(ctx, p),
        );
    }
    vars.insert("threaded", Value::Bool(threaded));
    let created = db_int(comment, "created", "value");
    let changed = db_int(comment, "changed", "value");
    let created_text = format_date(&ctx.config, created, "medium", "", "");
    vars.insert("author", username(owner.clone()));
    vars.insert("author_id", Value::str(&owner_uid.to_string()));
    vars.insert("new_indicator_timestamp", Value::str(&changed.to_string()));
    vars.insert("created", Value::str(&created_text));
    vars.insert(
        "changed",
        Value::str(&if changed == created {
            created_text.clone()
        } else {
            format_date(&ctx.config, changed, "medium", "", "")
        }),
    );
    // features.comment_user_picture (TRUE in core themes): the author's
    // `compact` user view.
    let picture_user = UserInfo {
        uid: owner_uid,
        name: String::new(),
        active: true,
    };
    vars.insert(
        "user_picture",
        Value::Array(rupal_module_node::view::user_view(
            ctx,
            &picture_user,
            "compact",
        )),
    );
    vars.insert(
        "submitted",
        pieces(vec![
            Value::str("Submitted by "),
            username(owner),
            Value::str(" on "),
            plain(&created_text),
        ]),
    );
    vars.insert(
        "permalink",
        if in_preview {
            front_link(Value::str("Permalink"))
        } else {
            permalink_link(cid, Value::str("Permalink"), false)
        },
    );
    let pid = db_int(comment, "pid", "target_id");
    let parent = if pid > 0 {
        storage(conn, "comment")
            .await?
            .load_entity(pid)
            .await
            .map_err(setup)?
    } else {
        None
    };
    if let Some(parent) = parent {
        let (parent_owner, _) = owner_object(ctx, conn, &parent).await?;
        let title = permalink_link(pid, Value::str(&text(&parent, "subject", "value")), true);
        vars.insert("parent_author", username(parent_owner.clone()));
        vars.insert("parent_title", title.clone());
        vars.insert(
            "parent",
            pieces(vec![
                Value::str("In reply to "),
                title,
                Value::str(" by "),
                username(parent_owner),
            ]),
        );
    } else {
        for k in [
            "parent_comment",
            "parent_author",
            "parent_created",
            "parent_changed",
            "parent_title",
            "parent_permalink",
            "parent",
        ] {
            vars.insert(k, Value::str(""));
        }
    }
    let subject = Value::str(&text(comment, "subject", "value"));
    vars.insert(
        "title",
        if in_preview {
            front_link(subject)
        } else {
            permalink_link(cid, subject, true)
        },
    );
    vars.insert(
        "status",
        Value::str(if in_preview {
            "preview"
        } else if db_int(comment, "status", "value") == 1 {
            "published"
        } else {
            "unpublished"
        }),
    );
    el.insert(VARS, Value::Array(vars));
    Ok(el)
}

fn field_set(ctx: &PageContext) -> Result<rupal_field::definitions::FieldConfigSet, PageError> {
    rupal_field::definitions::FieldConfigSet::from_config(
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

fn link(title: &str, url: &rupal_routing::Url) -> Value {
    Value::Array(arr(&[
        ("title", Value::str(title)),
        ("url", rupal_theme::values::url_value(url)),
    ]))
}

/// `CommentLazyBuilders::renderLinks()` + `buildLinks()`.
async fn render_links(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    args: &[Value],
) -> Result<PhpArray, PageError> {
    let mut out = PhpArray::new();
    out.insert("#theme", Value::str("links__comment"));
    out.insert("#pre_render", list(&[PRE_RENDER_LINKS]));
    out.insert(
        "#attributes",
        Value::Array(arr(&[("class", list(&["links", "inline"]))])),
    );
    if rupal_typed_data::php::to_bool(args.get(3).unwrap_or(&Value::Null)) {
        return Ok(out);
    }
    let conn = &request.services.conn;
    let cid = arg(args, 0).parse::<i64>().unwrap_or(0);
    let Some(comment) = storage(conn, "comment")
        .await?
        .load_entity(cid)
        .await
        .map_err(setup)?
    else {
        return Ok(out);
    };
    let host_type = text(&comment, "entity_type", "value");
    let host_id = db_int(&comment, "entity_id", "target_id");
    let field_name = text(&comment, "field_name", "value");
    let Some(host) = storage(conn, &host_type)
        .await?
        .load_entity(host_id)
        .await
        .map_err(setup)?
    else {
        return Ok(out);
    };
    let mut links = PhpArray::new();
    if host_status(ctx, &host, &field_name) == CommentingStatus::Open {
        let account = entity_form::access_account(&ctx.account);
        let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
        let actx = rupal_entity::access::EntityAccessContext {
            conn,
            hooks: snapshot.as_ref().map(|s| s.hooks()),
            multilingual: false,
            content_moderation: ctx.module_exists("content_moderation"),
        };
        let allowed = |op: &'static str| {
            let (actx, comment, account) = (&actx, &comment, &account);
            async move {
                rupal_entity::access::access(actx, comment, op, account)
                    .await
                    .map(|r| r.is_allowed())
                    .map_err(setup)
            }
        };
        let mut params = PhpArray::new();
        params.insert("comment", Value::Int(cid));
        if allowed("delete").await? {
            let url = rupal_routing::Url::from_route(
                "entity.comment.delete_form",
                params.clone(),
                arr(&[("language", Value::str(&comment.langcode()))]),
            );
            links.insert("comment-delete", link("Delete", &url));
        }
        if allowed("update").await? {
            let url = rupal_routing::Url::from_route(
                "entity.comment.edit_form",
                params.clone(),
                arr(&[("language", Value::str(&comment.langcode()))]),
            );
            links.insert("comment-edit", link("Edit", &url));
        }
        let published = db_int(&comment, "status", "value") == 1;
        let threaded =
            int(field_settings(ctx, &host.bundle(), &field_name).get("default_mode")) == 1;
        if published && ctx.account.has_permission("post comments") && threaded {
            let mut p = PhpArray::new();
            p.insert("entity_type", Value::str(&host_type));
            p.insert("entity", Value::Int(host_id));
            p.insert("field_name", Value::str(&field_name));
            p.insert("pid", Value::Int(cid));
            let url = rupal_routing::Url::from_route("comment.reply", p, PhpArray::new());
            links.insert("comment-reply", link("Reply", &url));
        }
        if !published && allowed("approve").await? {
            // The CSRF token of `comment.approve` (`_csrf_token`) is added by
            // the route processor of the URL generator.
            let url = rupal_routing::Url::from_route("comment.approve", params, PhpArray::new());
            links.insert("comment-approve", link("Approve", &url));
        }
        if links.is_empty() && !ctx.account.is_authenticated() {
            let message = forbidden_message(ctx, &host_type, host_id, &host.bundle(), &field_name);
            links.insert(
                "comment-forbidden",
                Value::Array(arr(&[("title", message)])),
            );
        }
    }
    let mut comment_links = PhpArray::new();
    comment_links.insert("#theme", Value::str("links__comment__comment"));
    comment_links.insert("#links", Value::Array(links));
    comment_links.insert(
        "#attributes",
        Value::Array(arr(&[("class", list(&["links", "inline"]))])),
    );
    out.insert("comment", Value::Array(comment_links));
    Ok(out)
}

/// `CommentManager::forbiddenMessage()`.
fn forbidden_message(
    ctx: &PageContext,
    entity_type: &str,
    entity_id: i64,
    bundle: &str,
    field_name: &str,
) -> Value {
    let authenticated_can_post = ctx
        .config
        .value("user.role.authenticated", &["permissions"])
        .and_then(Value::as_array)
        .is_some_and(|p| p.iter().any(|(_, v)| v.as_str() == Some("post comments")));
    if !authenticated_can_post {
        return Value::str("");
    }
    let form_location = int(field_settings(ctx, bundle, field_name).get("form_location"));
    let destination = if form_location == 0 {
        format!("/comment/reply/{entity_type}/{entity_id}/{field_name}#comment-form")
    } else {
        format!("/{entity_type}/{entity_id}#comment-form")
    };
    let q = rupal_component::url_helper::build_query(&arr(&[(
        "destination",
        Value::str(&destination),
    )]));
    let login = rupal_component::html::escape(&format!("/user/login?{q}"));
    let register = rupal_component::html::escape(&format!("/user/register?{q}"));
    let admin_only = ctx
        .config
        .string("user.settings", &["register"])
        .is_some_and(|r| r == "admin_only");
    let html = if admin_only {
        format!("<a href=\"{login}\">Log in</a> to post comments")
    } else {
        format!(
            "<a href=\"{login}\">Log in</a> or <a href=\"{register}\">register</a> to post comments"
        )
    };
    rupal_render::markup::markup_value(&html)
}

/// `CommentLazyBuilders::renderForm()`: the form of a new comment.
async fn render_form(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    args: &[Value],
) -> Result<Element, PageError> {
    let entity_id = arg(args, 1).parse::<i64>().unwrap_or(0);
    let (form, _) =
        crate::form::new_comment_form(ctx, request, &arg(args, 0), entity_id, &arg(args, 2), None)
            .await?;
    let fctx = crate::form::comment_form_context(&form, ctx, request);
    match rupal_page::form::run_form(&form, fctx).await? {
        rupal_page::ControllerResponse::Page(c) => Ok(c.element),
        _ => Err(PageError::NotImplemented(
            "a comment form submitted on the host page".into(),
        )),
    }
}

/// `CommentLinkBuilder::buildCommentedEntityLinks()` for the node of the
/// links lazy builder (node ID, view mode, langcode, ...).
async fn node_links(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    args: &[Value],
) -> Result<PhpArray, PageError> {
    let mut out = PhpArray::new();
    let view_mode = arg(args, 1);
    if matches!(
        view_mode.as_str(),
        "search_index" | "search_result" | "print" | "rss"
    ) {
        return Ok(out);
    }
    let nid = arg(args, 0).parse::<i64>().unwrap_or(0);
    let conn = &request.services.conn;
    let Some(node) = storage(conn, "node")
        .await?
        .load_entity(nid)
        .await
        .map_err(setup)?
    else {
        return Ok(out);
    };
    let bundle = node.bundle();
    let prefix = format!("field.field.node.{bundle}.");
    let mut fields: Vec<String> = ctx
        .config
        .objects
        .iter()
        .filter(|(n, f)| {
            n.starts_with(&prefix) && f.get("field_type").and_then(Value::as_str) == Some("comment")
        })
        .filter_map(|(_, f)| {
            f.get("field_name")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    fields.sort();
    let account = &ctx.account;
    for field_name in fields {
        let status = host_status(ctx, &node, &field_name);
        let mut links = PhpArray::new();
        let settings = field_settings(ctx, &bundle, &field_name);
        let separate = int(settings.get("form_location")) == 0;
        let mut node_params = PhpArray::new();
        node_params.insert("node", Value::Int(nid));
        let reply_url = || {
            let mut p = PhpArray::new();
            p.insert("entity_type", Value::str("node"));
            p.insert("entity", Value::Int(nid));
            p.insert("field_name", Value::str(&field_name));
            rupal_routing::Url::from_route(
                "comment.reply",
                p,
                arr(&[("fragment", Value::str("comment-form"))]),
            )
        };
        let node_url = |fragment: &str| {
            rupal_routing::Url::from_route(
                "entity.node.canonical",
                node_params.clone(),
                arr(&[
                    ("fragment", Value::str(fragment)),
                    ("language", Value::str(&node.langcode())),
                ]),
            )
        };
        let add_link = |url: rupal_routing::Url| {
            Value::Array(arr(&[
                ("title", Value::str("Add new comment")),
                (
                    "attributes",
                    Value::Array(arr(&[(
                        "title",
                        Value::str("Share your thoughts and opinions."),
                    )])),
                ),
                ("url", rupal_theme::values::url_value(&url)),
            ]))
        };
        if status != CommentingStatus::Hidden {
            let count = comment_count(conn, "node", nid, &field_name).await?;
            if view_mode == "teaser" {
                if account.has_permission("access comments") && count > 0 {
                    let title = if count == 1 {
                        "1 comment".to_owned()
                    } else {
                        format!("{count} comments")
                    };
                    links.insert(
                        "comment-comments",
                        Value::Array(arr(&[
                            ("title", Value::str(&title)),
                            (
                                "attributes",
                                Value::Array(arr(&[(
                                    "title",
                                    Value::str("Jump to the first comment."),
                                )])),
                            ),
                            ("url", rupal_theme::values::url_value(&node_url("comments"))),
                        ])),
                    );
                }
                if status == CommentingStatus::Open {
                    if account.has_permission("post comments") {
                        let url = if separate {
                            reply_url()
                        } else {
                            node_url("comment-form")
                        };
                        links.insert("comment-add", add_link(url));
                    } else if !account.is_authenticated() {
                        links.insert(
                            "comment-forbidden",
                            Value::Array(arr(&[(
                                "title",
                                forbidden_message(ctx, "node", nid, &bundle, &field_name),
                            )])),
                        );
                    }
                }
            } else if status == CommentingStatus::Open {
                if account.has_permission("post comments") {
                    if separate || (count > 0 && account.has_permission("access comments")) {
                        let url = if separate {
                            reply_url()
                        } else {
                            node_url("comment-form")
                        };
                        links.insert("comment-add", add_link(url));
                    }
                } else if !account.is_authenticated() {
                    links.insert(
                        "comment-forbidden",
                        Value::Array(arr(&[(
                            "title",
                            forbidden_message(ctx, "node", nid, &bundle, &field_name),
                        )])),
                    );
                }
            }
        }
        if !links.is_empty() {
            let mut el = PhpArray::new();
            el.insert(
                "#theme",
                Value::str(&format!("links__entity__comment__{field_name}")),
            );
            el.insert("#links", Value::Array(links));
            el.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["links", "inline"]))])),
            );
            out.insert(format!("comment__{field_name}").as_str(), Value::Array(el));
        }
    }
    Ok(out)
}
