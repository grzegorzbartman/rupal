//! Render-time callbacks of node pages: preprocess callbacks of the node,
//! user and core date theme hooks, the node links lazy builder and
//! `Link::preRenderLinks()`.

use std::sync::Arc;

use rupal_page::PageContext;
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{ArrayKey, PhpArray, PhpObject, Value};
use rupal_render::{Element, RenderError};
use rupal_theme::PreprocessContext;
use rupal_theme::values::{TWIG_METHODS, attribute_array, attribute_value};

use crate::view::RENDER_LINKS;

/// `Link::preRenderLinks()`.
pub const PRE_RENDER_LINKS: &str = "Drupal\\Core\\Render\\Element\\Link::preRenderLinks";

fn object(v: Option<&Value>) -> Option<&PhpObject> {
    match v {
        Some(Value::Object(o)) => Some(o),
        _ => None,
    }
}

fn method<'a>(o: &'a PhpObject, name: &str) -> Option<&'a Value> {
    match o.prop(TWIG_METHODS) {
        Some(Value::Array(m)) => m.get(name),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// PHP `empty()` of a value.
fn empty(v: Option<&Value>) -> bool {
    v.is_none_or(rupal_render::markup::php_empty)
}

fn children(a: &PhpArray) -> Vec<ArrayKey> {
    a.iter()
        .filter(|(k, v)| {
            !matches!(k, ArrayKey::Str(s) if s.first() == Some(&b'#')) && !matches!(v, Value::Null)
        })
        .map(|(k, _)| k.clone())
        .collect()
}

fn elements(v: &PhpArray, name: &str) -> PhpArray {
    match v.get(name) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `NodeThemeHooks::preprocessNode()`.
pub fn preprocess_node(v: &mut PhpArray, ctx: &PageContext, pctx: &PreprocessContext<'_>) {
    let mut el = elements(v, "elements");
    v.insert(
        "view_mode",
        el.get("#view_mode").cloned().unwrap_or(Value::Null),
    );
    let node_value = el.get("#node").cloned().unwrap_or(Value::Null);
    v.insert("node", node_value.clone());
    let node = object(Some(&node_value)).cloned();
    // `enable_base_field_custom_preprocess_skipping` is not set for nodes:
    // created, uid and title are always made available separately.
    let date = el
        .get("created")
        .filter(|x| !empty(Some(x)))
        .cloned()
        .unwrap_or_else(|| Value::str(""));
    let author = el
        .get("uid")
        .filter(|x| !empty(Some(x)))
        .cloned()
        .unwrap_or_else(|| Value::str(""));
    v.insert("date", date);
    v.insert("author_name", author);
    el.remove("created");
    el.remove("uid");
    if let Some(title) = el.remove("title") {
        v.insert("label", title);
    }
    // `$node->toUrl('canonical', ['language' => $node->language()])
    // ->toString()`: through the outbound path processors (alias, language
    // prefix).
    let url = node.as_ref().map(|n| {
        let mut params = PhpArray::new();
        params.insert("node", n.prop("nid").cloned().unwrap_or(Value::Null));
        let mut options = PhpArray::new();
        if let Some(langcode) = method(n, crate::view::LANGCODE_METHOD) {
            options.insert("language", langcode.clone());
        }
        let route = rupal_routing::Url::from_route("entity.node.canonical", params, options);
        (pctx.url)(&route).unwrap_or_else(|| text(n.prop("url")))
    });
    v.insert("url", url.map_or(Value::Null, |u| Value::str(&u)));
    let nid = node
        .as_ref()
        .and_then(|n| method(n, "id"))
        .map(|x| text(Some(x)))
        .unwrap_or_default();
    let page = text(v.get("view_mode")) == "full"
        && ctx.request.route == "entity.node.canonical"
        && ctx.request.raw_parameter("node") == Some(nid.as_str());
    v.insert("page", Value::Bool(page));
    let mut content = match v.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    for k in children(&el) {
        if let Some(x) = el.get(k.clone()) {
            content.insert(k, x.clone());
        }
    }
    v.insert("content", Value::Array(content));
    v.insert("elements", Value::Array(el));
    // `date` is set: display the post information.
    v.insert("author_attributes", attribute_value(PhpArray::new()));
    let display_submitted = node
        .as_ref()
        .is_some_and(|n| truthy(n.prop("display_submitted")));
    v.insert("display_submitted", Value::Bool(display_submitted));
    let user_picture = ctx
        .theme_setting(&["features", "node_user_picture"])
        .is_some_and(rupal_typed_data::php::to_bool);
    if display_submitted
        && user_picture
        && let Some(picture) = node.as_ref().and_then(|n| n.prop("author_picture"))
    {
        v.insert("author_picture", picture.clone());
    }
    // LocaleThemeHooks::preprocessNode(): a node in
    // another language than the page gets `lang` (`dir` when the
    // directions differ: not ported, every configured language is ltr).
    if ctx.module_exists("locale") {
        let langcode = node
            .as_ref()
            .and_then(|n| method(n, crate::view::LANGCODE_METHOD))
            .map(|x| text(Some(x)))
            .unwrap_or_default();
        if !langcode.is_empty() && langcode != "und" && langcode != ctx.request.language.interface {
            let mut attrs = v
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            attrs.insert("lang", Value::str(&langcode));
            let object = !matches!(v.get("attributes"), Some(Value::Array(_)) | None);
            v.insert(
                "attributes",
                if object {
                    attribute_value(attrs)
                } else {
                    Value::Array(attrs)
                },
            );
        }
    }
}

/// `NodeThemeHooks::preprocessFieldNode()`.
pub fn preprocess_field_node(v: &mut PhpArray) {
    let el = elements(v, "element");
    // The page title is inline (inside <h1>); created, uid and title
    // are inline in node.html.twig.
    if truthy(el.get("#is_page_title"))
        || matches!(
            text(v.get("field_name")).as_str(),
            "created" | "uid" | "title"
        )
    {
        v.insert("is_inline", Value::Bool(true));
    }
}

/// `UserThemeHooks::preprocessUser()`.
pub fn preprocess_user(v: &mut PhpArray) {
    let el = elements(v, "elements");
    v.insert("user", el.get("#user").cloned().unwrap_or(Value::Null));
    let mut content = match v.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    for k in children(&el) {
        if let Some(x) = el.get(k.clone()) {
            content.insert(k, x.clone());
        }
    }
    if !content.is_empty() {
        v.insert("content", Value::Array(content));
    }
}

/// `UserThemeHooks::preprocessUsername()` for user objects of node pages
/// ([`crate::view::account_object`]); other values use the anonymous port.
pub fn preprocess_username(v: &mut PhpArray, pctx: &rupal_theme::PreprocessContext<'_>) {
    let Some(account) = object(v.get("account")).cloned() else {
        rupal_theme::preprocess::preprocess_username_anonymous(v, pctx);
        return;
    };
    let uid = account.prop("uid").and_then(Value::as_int).unwrap_or(0);
    if uid == 0 {
        // The anonymous user entity: display name from `user.settings`
        // (`Anonymous` on the reference site), " (not verified)".
        rupal_theme::preprocess::preprocess_username_anonymous(v, pctx);
        // Comment::getOwner(): the anonymous user with the comment's author
        // name (`getDisplayName()` returns it; empty: the anonymous label).
        let name = text(account.prop("name"));
        if !name.is_empty() {
            v.insert("name_raw", Value::str(&name));
            if name.chars().count() > 20 {
                v.insert(
                    "name",
                    Value::str(&rupal_component::unicode::truncate(
                        &name, 15, false, true, 1,
                    )),
                );
                v.insert("truncated", Value::Bool(true));
            } else {
                v.insert("name", Value::str(&name));
            }
        }
        return;
    }
    v.insert("extra", Value::str(""));
    v.insert("uid", Value::Int(uid));
    let mut name = text(account.prop("name"));
    v.insert("name_raw", Value::str(&name));
    if name.chars().count() > 20 {
        name = rupal_component::unicode::truncate(&name, 15, false, true, 1);
        v.insert("truncated", Value::Bool(true));
    } else {
        v.insert("truncated", Value::Bool(false));
    }
    v.insert("name", Value::str(&name));
    let profile_access = truthy(account.prop("profile_access"));
    v.insert("profile_access", Value::Bool(profile_access));
    if uid > 0 && profile_access {
        let mut attrs = v
            .get("attributes")
            .and_then(attribute_array)
            .unwrap_or_default();
        attrs.insert("title", Value::str("View user profile."));
        // The page's URL generator: the URL language's prefix.
        let mut params = PhpArray::new();
        params.insert("user", Value::Int(uid));
        let href = (pctx.url)(&rupal_routing::Url::from_route(
            "entity.user.canonical",
            params,
            PhpArray::new(),
        ))
        .unwrap_or_else(|| format!("/user/{uid}"));
        attrs.insert("href", Value::str(&href));
        v.insert("attributes", Value::Array(attrs));
        v.insert("link_path", Value::str(&format!("user/{uid}")));
    }
}

/// `DatePreprocess::preprocessTime()` (formatters always pass `text` and
/// `datetime`).
pub fn preprocess_time(v: &mut PhpArray) {
    if empty(v.get("text"))
        && let Some(datetime) = v
            .get("attributes")
            .and_then(attribute_array)
            .and_then(|a| a.get("datetime").cloned())
    {
        v.insert("text", datetime);
    }
}

/// `NodeViewBuilder::renderLinks()` without the database: the links of
/// every view mode except `teaser` (the read more link needs the node's
/// label: [`render_links_async`]).
fn render_links(args: &[Value]) -> Result<Element, RenderError> {
    let view_mode = text(args.get(1));
    if view_mode == "teaser" {
        return Err(RenderError::Callback {
            name: RENDER_LINKS.into(),
            message: format!(
                "{}node links in the teaser view mode without a request",
                rupal_page::error::NOT_IMPLEMENTED_MARK
            ),
        });
    }
    Element::from_php(&links_build(None))
}

/// PHP `strip_tags()` for labels: drops each `<...>` tag (not the full PHP
/// state machine: comments and quoted `>` inside tags are not handled).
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

/// `renderLinks()`'s render array (`buildLinks()`): `read_more` is the
/// node ID and label of a teaser.
fn links_build(read_more: Option<(&str, &str)>) -> PhpArray {
    let mut class = PhpArray::new();
    class.push(Value::str("links"));
    class.push(Value::str("inline"));
    let mut attributes = PhpArray::new();
    attributes.insert("class", Value::Array(class));
    let mut node_links = PhpArray::new();
    node_links.insert("#theme", Value::str("links__node__node"));
    let mut links = PhpArray::new();
    if let Some((nid, label)) = read_more {
        // strip_tags($entity->label()); t() escapes the `@title` value.
        let stripped = strip_tags(label);
        let title = format!(
            "Read more<span class=\"visually-hidden\"> about {}</span>",
            rupal_component::html::escape(&stripped)
        );
        let mut params = PhpArray::new();
        params.insert("node", Value::str(nid));
        let url = rupal_routing::Url::from_route("entity.node.canonical", params, PhpArray::new());
        // `language` adds `hreflang` after the given attributes
        // (LinkGenerator::generate()).
        let mut link_attrs = PhpArray::new();
        link_attrs.insert("rel", Value::str("tag"));
        link_attrs.insert("title", Value::str(&stripped));
        link_attrs.insert("hreflang", Value::str("en"));
        let mut link = PhpArray::new();
        link.insert("title", rupal_render::markup::markup_value(&title));
        link.insert("url", rupal_theme::values::url_value(&url));
        link.insert("attributes", Value::Array(link_attrs));
        links.insert("node-readmore", Value::Array(link));
    }
    node_links.insert("#links", Value::Array(links));
    node_links.insert("#attributes", Value::Array(attributes.clone()));
    let mut pre_render = PhpArray::new();
    pre_render.push(Value::str(PRE_RENDER_LINKS));
    let mut out = PhpArray::new();
    out.insert("#theme", Value::str("links__node"));
    out.insert("#pre_render", Value::Array(pre_render));
    out.insert("#attributes", Value::Array(attributes));
    out.insert("node", Value::Array(node_links));
    out
}

/// `NodeViewBuilder::renderLinks()` with the database: loads the node's
/// label for the read more link of a teaser.
async fn render_links_async(
    conn: Arc<rupal_database::Connection>,
    args: Vec<Value>,
) -> Result<Element, RenderError> {
    let view_mode = text(args.get(1));
    if view_mode != "teaser" {
        return render_links(&args);
    }
    let nid = text(args.first());
    let langcode = text(args.get(2));
    let label = conn
        .fetch_field(
            "SELECT [title] FROM {node_field_data} WHERE [nid] = :nid AND [langcode] = :langcode",
            &rupal_database::args![":nid" => nid.parse::<i64>().unwrap_or(-1), ":langcode" => langcode],
        )
        .await
        .map_err(|e| RenderError::Callback {
            name: RENDER_LINKS.into(),
            message: e.to_string(),
        })?
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    Element::from_php(&links_build(Some((&nid, &label))))
}

/// Registers the node links lazy builder with the request's database (it
/// replaces the one of [`render_setup`]).
#[rupal_hook::hook(rupal_page::hooks::RequestCallbacks)]
pub fn request_callbacks(args: &mut rupal_page::hooks::RequestCallbacksArgs<'_>) {
    let conn = Arc::clone(&args.request.services.conn);
    args.callbacks.lazy_builder(RENDER_LINKS, move |a| {
        Box::pin(render_links_async(Arc::clone(&conn), a))
    });
    // The `entity_reference_entity_view` lazy builder for node targets;
    // with the media module, the media
    // crate registers it for media and node targets.
    if args.ctx.module_exists("media") {
        return;
    }
    let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
    let guard = Arc::new(crate::view::RecursiveRenderGuard::default());
    args.callbacks
        .lazy_builder(rupal_field::formatter::ENTITY_VIEW_LAZY_BUILDER, move |a| {
            let (ctx, request) = (Arc::clone(&ctx), Arc::clone(&request));
            let over_limit = guard.over_limit(&a);
            Box::pin(async move {
                if over_limit {
                    return Element::from_php(&PhpArray::new());
                }
                let php = crate::view::reference_view(&ctx, &request, &a)
                    .await
                    .map_err(|e| RenderError::Callback {
                        name: rupal_field::formatter::ENTITY_VIEW_LAZY_BUILDER.to_owned(),
                        message: match e.not_implemented() {
                            Some(reason) => {
                                format!("{}{reason}", rupal_page::error::NOT_IMPLEMENTED_MARK)
                            }
                            None => e.to_string(),
                        },
                    })?;
                Element::from_php(&php)
            })
        });
}

/// `Link::preRenderLinks()`: child `#links` move to the parent.
fn pre_render_links(el: Element) -> Result<Element, RenderError> {
    let mut a = el.to_php();
    let mut all = match a.get("#links") {
        Some(Value::Array(l)) => l.clone(),
        _ => PhpArray::new(),
    };
    if !a.contains_key("#attributes") {
        a.insert("#attributes", Value::Array(PhpArray::new()));
    }
    for k in children(&a) {
        let Some(Value::Array(child)) = a.get(k.clone()).cloned() else {
            continue;
        };
        let visible = !matches!(child.get("#access"), Some(Value::Bool(false)));
        if let Some(Value::Array(links)) = child.get("#links")
            && !truthy(child.get("#printed"))
            && visible
        {
            for (lk, lv) in links.iter() {
                if !all.contains_key(lk.clone()) {
                    all.insert(lk.clone(), lv.clone());
                }
            }
            let mut child = child.clone();
            child.insert("#printed", Value::Bool(true));
            a.insert(k, Value::Array(child));
        }
    }
    a.insert("#links", Value::Array(all));
    Element::from_php(&a)
}

/// `NodeThemeHooks::preprocessNodeAddList()`: `types` from `content` (the
/// node types the user may create, as `id`, `label`, `description` arrays
/// from `NodeController::addPage()`): the add link and the description of
/// each type.
pub fn preprocess_node_add_list(v: &mut PhpArray) {
    let mut types = PhpArray::new();
    if let Some(Value::Array(content)) = v.get("content") {
        for (_, t) in content.iter() {
            let Value::Array(t) = t else { continue };
            let id = text(t.get("id"));
            let mut params = PhpArray::new();
            params.insert("node_type", Value::str(&id));
            let url = rupal_routing::Url::from_route("node.add", params, PhpArray::new());
            let mut link = PhpArray::new();
            link.insert("#type", Value::str("link"));
            link.insert("#title", Value::str(&text(t.get("label"))));
            link.insert("#url", rupal_theme::values::url_value(&url));
            let mut description = PhpArray::new();
            description.insert("#markup", Value::str(&text(t.get("description"))));
            let mut item = PhpArray::new();
            item.insert("type", Value::str(&id));
            item.insert("add_link", Value::Array(link));
            item.insert("description", Value::Array(description));
            types.insert(id.as_str(), Value::Array(item));
        }
    }
    v.insert("types", Value::Array(types));
}

/// Registers the node page callbacks.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    let c = Arc::clone(&ctx);
    args.preprocess.register(
        "Drupal\\node\\Hook\\NodeThemeHooks:preprocessNode",
        move |v, pctx| {
            preprocess_node(v, &c, pctx);
        },
    );
    args.preprocess.register(
        "Drupal\\node\\Hook\\NodeThemeHooks:preprocessNodeAddList",
        |v, _| preprocess_node_add_list(v),
    );
    args.preprocess
        .register("node_preprocess_field__node", |v, _| {
            preprocess_field_node(v)
        });
    let c = Arc::clone(&ctx);
    args.preprocess
        .register("node_preprocess_html", move |v, _| {
            if let Some((_, Value::Object(node))) =
                c.request.parameters.iter().find(|(k, _)| k == "node")
                && node.class.as_str() == crate::view::NODE_CLASS
            {
                v.insert("node_type", Value::str(&text(node.prop("type"))));
            }
        });
    args.preprocess.register(
        "Drupal\\user\\Hook\\UserThemeHooks:preprocessUser",
        |v, _| {
            preprocess_user(v);
        },
    );
    args.preprocess.register(
        "Drupal\\user\\Hook\\UserThemeHooks:preprocessUsername",
        preprocess_username,
    );
    args.preprocess.register(
        "Drupal\\Core\\Datetime\\DatePreprocess:preprocessTime",
        |v, _| {
            preprocess_time(v);
        },
    );
    // NodeThemeHooks::themeSuggestionsNode().
    args.suggestions.hook("node", "node", |v| {
        let el = match v.get("elements") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let view_mode = text(el.get("#view_mode")).replace('.', "_");
        let (bundle, id) = match el.get("#node") {
            Some(Value::Object(node)) => (text(node.prop("type")), text(node.prop("nid"))),
            _ => (String::new(), String::new()),
        };
        vec![
            format!("node__{view_mode}"),
            format!("node__{bundle}"),
            format!("node__{bundle}__{view_mode}"),
            format!("node__{id}"),
            format!("node__{id}__{view_mode}"),
        ]
    });
    args.callbacks.lazy_builder_sync(RENDER_LINKS, render_links);
    args.callbacks
        .pre_render(PRE_RENDER_LINKS, |el, _| pre_render_links(el));
}

#[cfg(test)]
mod add_list_tests {
    use super::*;

    /// `node_add_list`: one entry per type of `content`, keyed by the type,
    /// with the add link (route `node.add`) and the description as markup.
    #[test]
    fn preprocess_node_add_list_builds_types() {
        let mut article = PhpArray::new();
        article.insert("id", Value::str("article"));
        article.insert("label", Value::str("Article"));
        article.insert("description", Value::str("Time-sensitive content."));
        let mut content = PhpArray::new();
        content.insert("article", Value::Array(article));
        let mut v = PhpArray::new();
        v.insert("content", Value::Array(content));
        preprocess_node_add_list(&mut v);
        let Some(Value::Array(types)) = v.get("types") else {
            panic!("no types");
        };
        let Some(Value::Array(t)) = types.get("article") else {
            panic!("no article");
        };
        assert_eq!(text(t.get("type")), "article");
        let Some(Value::Array(link)) = t.get("add_link") else {
            panic!("no link");
        };
        assert_eq!(text(link.get("#type")), "link");
        assert_eq!(text(link.get("#title")), "Article");
        let Some(Value::Array(d)) = t.get("description") else {
            panic!("no description");
        };
        assert_eq!(text(d.get("#markup")), "Time-sensitive content.");

        let mut empty = PhpArray::new();
        preprocess_node_add_list(&mut empty);
        assert!(matches!(empty.get("types"), Some(Value::Array(a)) if a.is_empty()));
    }
}
