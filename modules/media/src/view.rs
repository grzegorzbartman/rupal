//! The media display: `EntityViewBuilder::view()`
//! for media items (build defaults, components through the shared field
//! rendering of the node crate, contextual links), the `media` theme hook
//! (`MediaThemeHooks::theme()`, `preprocessMedia()`,
//! `MediaThemeSuggestionsHooks::themeSuggestionsMedia()`), and the lazy
//! builder [`ENTITY_VIEW_LAZY_BUILDER`] of the `entity_reference_entity_view`
//! formatter (rupal-field) for media and node targets (node targets), and the `oembed` formatter
//! (`OEmbedFormatter::viewElements()` for video and rich resources).

use std::sync::Arc;

use rupal_field::entity_view::{FieldDisplayDefault, RenderDisplay, collect_render_display};
use rupal_field::formatter::ENTITY_VIEW_LAZY_BUILDER;
use rupal_module_node::view::{NodePage, PageEnvironment, field_element, load_entity_in};
use rupal_page::hooks::{RenderSetup, RenderSetupArgs, RequestCallbacks, RequestCallbacksArgs};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{ClassName, PhpArray, PhpObject, Value};
use rupal_render::{Element, RenderError};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

use crate::{arr, list};

/// The class of media objects in render arrays (`#media`).
pub const MEDIA_CLASS: &str = "Drupal\\media\\Entity\\Media";
const PREPROCESS_MEDIA: &str = "Drupal\\media\\Hook\\MediaThemeHooks:preprocessMedia";

rupal_theme::register_extension_theme!(module "media", registration);

/// What the media module adds to the theme registry (`hook_theme()`).
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("media")
                .render_element("elements")
                .initial_preprocess(PREPROCESS_MEDIA),
            ThemeHookDef::new("media_reference_help")
                .render_element("element")
                .base_hook("field_multiple_value_form"),
            ThemeHookDef::new("media_oembed_iframe").variables([
                ("resource", Value::Null),
                ("media", Value::Null),
                ("placeholder_token", Value::str("")),
            ]),
            ThemeHookDef::new("media_embed_error").variables([
                ("message", Value::Null),
                ("attributes", Value::Array(PhpArray::new())),
            ]),
        ],
        preprocess: Vec::new(),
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

/// Registers the entity view lazy builder for media and node targets
/// (without the media module the node crate registers it for node targets).
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    if !args.ctx.module_exists("media") {
        return;
    }
    let (ctx, request) = (Arc::clone(args.ctx), Arc::clone(args.request));
    let guard = Arc::new(rupal_module_node::view::RecursiveRenderGuard::default());
    args.callbacks
        .lazy_builder(ENTITY_VIEW_LAZY_BUILDER, move |a| {
            let (ctx, request) = (Arc::clone(&ctx), Arc::clone(&request));
            let over_limit = guard.over_limit(&a);
            Box::pin(async move {
                if over_limit {
                    return Element::from_php(&PhpArray::new());
                }
                let php = entity_view(&ctx, &request, &a)
                    .await
                    .map_err(|e| page_err(ENTITY_VIEW_LAZY_BUILDER, &e))?;
                Element::from_php(&php)
            })
        });
}

/// The preprocess callback and the theme suggestions of `media`.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    args.preprocess
        .register(PREPROCESS_MEDIA, |v, _| preprocess_media(v));
    let ctx = Arc::clone(args.ctx);
    args.suggestions.hook("media", "media", move |v| {
        let el = match v.get("elements") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let view_mode = el
            .get("#view_mode")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default()
            .replace('.', "_");
        let bundle = el
            .get("#media")
            .and_then(|m| match m {
                Value::Object(o) => o.props.get("bundle").cloned(),
                _ => None,
            })
            .and_then(|b| rupal_typed_data::php::to_string(&b))
            .unwrap_or_default();
        let source = ctx
            .config
            .string(&format!("media.type.{bundle}"), &["source"])
            .unwrap_or_default();
        // `oembed:video` is a derivative: `source_oembed__derivative_video`.
        let source = match source.split_once(':') {
            Some((base, derivative)) => format!("{base}__derivative_{derivative}"),
            None => source,
        };
        vec![
            format!("media__{view_mode}"),
            format!("media__{bundle}"),
            format!("media__{bundle}__{view_mode}"),
            format!("media__source_{source}"),
        ]
    });
}

/// `MediaThemeHooks::preprocessMedia()`: `media`, `view_mode`, `name` and
/// the children as `content`.
pub fn preprocess_media(v: &mut PhpArray) {
    let Some(Value::Array(elements)) = v.get("elements").cloned() else {
        return;
    };
    let media = elements.get("#media").cloned().unwrap_or(Value::Null);
    let name = match &media {
        Value::Object(o) => o.props.get("name").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    v.insert("media", media);
    v.insert(
        "view_mode",
        elements.get("#view_mode").cloned().unwrap_or(Value::Null),
    );
    v.insert("name", name);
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
}

fn value(page: &NodePage, field: &str, property: &str) -> String {
    page.node
        .get_value(field, property)
        .and_then(rupal_database::Value::to_php_string)
        .unwrap_or_default()
}

/// The media object in render arrays (`#media`): the values that the
/// templates and preprocess read.
pub fn media_object(page: &NodePage) -> Value {
    let id = page.node.id().unwrap_or(0);
    let bundle = page.node.bundle();
    let name = value(page, "name", "value");
    let published = value(page, "status", "value") == "1";
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&id.to_string()));
    methods.insert("uuid", Value::str(&value(page, "uuid", "value")));
    methods.insert("label", Value::str(&name));
    methods.insert("getName", Value::str(&name));
    methods.insert("bundle", Value::str(&bundle));
    methods.insert("getEntityTypeId", Value::str("media"));
    methods.insert("isNew", Value::Bool(false));
    methods.insert("isPublished", Value::Bool(published));
    methods.insert("getOwnerId", Value::str(&value(page, "uid", "target_id")));
    methods.insert(
        "getCreatedTime",
        Value::str(&value(page, "created", "value")),
    );
    methods.insert(
        "getChangedTime",
        Value::str(&value(page, "changed", "value")),
    );
    let mut props = PhpArray::new();
    props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
    props.insert("mid", Value::Int(id));
    props.insert("bundle", Value::str(&bundle));
    props.insert("name", Value::str(&name));
    Value::Object(PhpObject {
        class: ClassName::new(MEDIA_CLASS),
        props,
    })
}

/// The base field `view` display options of media (`Media::
/// baseFieldDefinitions()`; all display-configurable; also the defaults of
/// the Field UI display forms).
pub fn base_display_options(name: &str) -> Option<PhpArray> {
    Some(match name {
        "thumbnail" => arr(&[
            ("type", Value::str("image")),
            ("weight", Value::Int(5)),
            ("label", Value::str("hidden")),
            (
                "settings",
                Value::Array(arr(&[("image_style", Value::str("thumbnail"))])),
            ),
        ]),
        "uid" => arr(&[
            ("label", Value::str("hidden")),
            ("type", Value::str("author")),
            ("weight", Value::Int(0)),
        ]),
        "created" => arr(&[
            ("label", Value::str("hidden")),
            ("type", Value::str("timestamp")),
            ("weight", Value::Int(0)),
        ]),
        _ => return None,
    })
}

/// The display of a media type in a view mode (no extra fields).
pub fn render_display(ctx: &PageContext, page: &NodePage, view_mode: &str) -> RenderDisplay {
    let defaults: Vec<FieldDisplayDefault> = page
        .fields
        .iter()
        .map(|f| FieldDisplayDefault {
            name: f.name.clone(),
            configurable: true,
            options: base_display_options(&f.name).unwrap_or_default(),
        })
        .collect();
    collect_render_display(
        |name| ctx.config.get(name),
        "media",
        &page.node.bundle(),
        view_mode,
        &defaults,
        &[],
    )
}

/// `EntityViewBuilder::view($media, $view_mode)` with the built
/// components (the lazy builder [`ENTITY_VIEW_LAZY_BUILDER`]; arguments:
/// `media`, ID, view mode, langcode). An empty array when the item does
/// not exist.
///
/// # Errors
///
/// Other entity types (not ported), database errors, unported formatters.
pub async fn entity_view(
    ctx: &Arc<PageContext>,
    request: &Arc<ControllerRequest>,
    args: &[Value],
) -> Result<PhpArray, PageError> {
    let entity_type = arg(args, 0);
    if entity_type != "media" && entity_type != "node" {
        return Err(PageError::NotImplemented(format!(
            "entity_reference_entity_view of {entity_type} entities"
        )));
    }
    let id = arg(args, 1).parse::<i64>().unwrap_or(0);
    let view_mode = arg(args, 2);
    // `getEntitiesToView()`: the translation in the host item's language.
    let langcode = arg(args, 3);
    let conn = &request.services.conn;
    let lc = (!langcode.is_empty()).then_some(langcode.as_str());
    if entity_type == "node" {
        return rupal_module_node::view::reference_view(ctx, request, args).await;
    }
    let Some(page) = load_entity_in(conn, &ctx.config, "media", id, lc).await? else {
        return Ok(PhpArray::new());
    };
    let display = render_display(ctx, &page, &view_mode);
    if !display
        .components
        .iter()
        .any(|c| c.formatter.as_deref() == Some("oembed"))
    {
        return view(ctx, &page, &view_mode);
    }
    let ctx = crate::media_form::media_settings_context(ctx, conn).await;
    let mut resources = Vec::new();
    for c in display
        .components
        .iter()
        .filter(|c| c.formatter.as_deref() == Some("oembed"))
    {
        let url = value(&page, &c.name, "value");
        if !url.is_empty() {
            let setting = |k: &str| {
                c.settings
                    .get(k)
                    .and_then(rupal_typed_data::php::to_string)
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0)
            };
            let resource = oembed_resource(
                &ctx,
                request,
                &url,
                setting("max_width"),
                setting("max_height"),
            )
            .await?;
            resources.push((url, resource));
        }
    }
    view_with(&ctx, &page, &view_mode, &resources)
}

/// The resource of an oEmbed URL (`UrlResolver::getResourceUrl()`,
/// `ResourceFetcher::fetchResource()`), `None` when it cannot be fetched
/// (PHP logs the error and renders nothing for the item).
pub(crate) async fn oembed_resource(
    ctx: &PageContext,
    request: &ControllerRequest,
    url: &str,
    max_width: i64,
    max_height: i64,
) -> Result<Option<crate::oembed::Resource>, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let client =
        rupal_http_client::ClientFactory::new(request.services.settings.http_client_config.clone())
            .from_options(&Default::default())
            .map_err(|e| PageError::Setup(e.to_string()))?;
    let fetcher = crate::oembed::Fetcher::new(client);
    let stored = crate::media_form::read_providers_row(&conn).await;
    let now = request.services.time.current_time();
    let providers_url = ctx
        .config
        .string("media.settings", &["oembed_providers_url"])
        .unwrap_or_default();
    let result = async {
        let providers = fetcher
            .providers(stored, now, &providers_url, move |row| async move {
                crate::media_form::write_providers_row(&conn, &row).await;
            })
            .await?;
        let provider = crate::oembed::provider_by_url(&providers, url)?;
        fetcher
            .resource(&crate::oembed::resource_url_sized(
                provider, url, max_width, max_height,
            ))
            .await
    }
    .await;
    match result {
        Ok(r) => Ok(Some(r)),
        Err(crate::oembed::OEmbedError::NotImplemented(what)) => {
            Err(PageError::NotImplemented(what))
        }
        Err(_) => Ok(None),
    }
}

/// `OEmbedFormatter::viewElements()` for a `link` resource (a link to the
/// source URL with the resource title) or a `photo` resource (the `image`
/// theme hook on the resource URL); `None` for video and rich resources.
fn link_or_photo(url: &str, resource: &crate::oembed::Resource, loading: &str) -> Option<PhpArray> {
    let int_or_null = |n: Option<i64>| n.map_or(Value::Null, Value::Int);
    match resource.kind.as_str() {
        "link" => {
            // `Url::fromUri($value)`: the source URL (an http(s) URL of a
            // provider) is external.
            let link = rupal_routing::Url {
                target: rupal_routing::UrlTarget::Unrouted {
                    uri: url.to_owned(),
                    external: true,
                },
                options: PhpArray::new(),
            };
            Some(arr(&[
                (
                    "#title",
                    resource.title.as_deref().map_or(Value::Null, Value::str),
                ),
                ("#type", Value::str("link")),
                ("#url", rupal_theme::values::url_value(&link)),
            ]))
        }
        "photo" => Some(arr(&[
            ("#theme", Value::str("image")),
            (
                "#uri",
                Value::str(resource.url.as_deref().unwrap_or_default()),
            ),
            ("#width", int_or_null(resource.width)),
            ("#height", int_or_null(resource.height)),
            (
                "#attributes",
                Value::Array(arr(&[("loading", Value::str(loading))])),
            ),
        ])),
        _ => None,
    }
}

/// `OEmbedFormatter::viewElements()` for one item: a link to the source
/// URL for a `link` resource, the `image` theme hook for a `photo`
/// resource (neither gets the resource's cacheability, like PHP), the
/// iframe of a video or rich resource.
fn oembed_item(
    ctx: &PageContext,
    settings: &PhpArray,
    url: &str,
    resource: &crate::oembed::Resource,
) -> Result<PhpArray, PageError> {
    let loading = match settings.get("loading") {
        Some(Value::Array(l)) => l
            .get("attribute")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| "lazy".into()),
        _ => "lazy".into(),
    };
    if let Some(element) = link_or_photo(url, resource, &loading) {
        return Ok(element);
    }
    let setting = |k: &str| {
        settings
            .get(k)
            .and_then(rupal_typed_data::php::to_string)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let (max_width, max_height) = (setting("max_width"), setting("max_height"));
    let hash = crate::iframe::iframe_hash(ctx, url, max_width, max_height);
    let mut query = PhpArray::new();
    query.insert("url", Value::str(url));
    query.insert("max_width", Value::Int(max_width));
    query.insert("max_height", Value::Int(max_height));
    query.insert("hash", Value::str(&hash));
    let base = ctx
        .config
        .string("media.settings", &["iframe_domain"])
        .filter(|d| !d.is_empty())
        .map_or_else(
            || format!("http://{}", rupal_page::form::http_host(ctx)),
            |d| d.trim_end_matches('/').to_owned(),
        );
    let src = format!(
        "{base}/media/oembed?{}",
        rupal_component::url_helper::build_query(&query)
    );
    let dim = |n: Option<i64>, max: i64| match n {
        Some(n) if n != 0 => Value::Int(n),
        _ => Value::Int(max),
    };
    let mut attributes = arr(&[
        ("src", Value::str(&src)),
        ("scrolling", Value::Bool(false)),
        ("width", dim(resource.width, max_width)),
        ("height", dim(resource.height, max_height)),
        ("class", list(&["media-oembed-content"])),
        ("loading", Value::str(&loading)),
    ]);
    if let Some(title) = resource.title.as_deref().filter(|t| !t.is_empty()) {
        attributes.insert("title", Value::str(title));
    }
    let mut cache = PhpArray::new();
    cache.insert("contexts", Value::Array(PhpArray::new()));
    cache.insert("tags", list(&["config:media.settings"]));
    cache.insert(
        "max-age",
        Value::Int(resource.cache_age.map_or(-1, |a| a.clamp(0, 157_680_000))),
    );
    Ok(arr(&[
        ("#type", Value::str("html_tag")),
        ("#tag", Value::str("iframe")),
        ("#attributes", Value::Array(attributes)),
        (
            "#attached",
            Value::Array(arr(&[("library", list(&["media/oembed.formatter"]))])),
        ),
        ("#cache", Value::Array(cache)),
    ]))
}

/// The media render array of a loaded item (`getBuildDefaults()`,
/// `buildComponents()`, `addContextualLinks()`).
///
/// # Errors
///
/// Unported formatters.
pub fn view(ctx: &PageContext, page: &NodePage, view_mode: &str) -> Result<PhpArray, PageError> {
    view_with(ctx, page, view_mode, &[])
}

/// [`view`] with the fetched oEmbed resources (URL => resource) of the
/// `oembed` components.
///
/// # Errors
///
/// Unported formatters.
pub fn view_with(
    ctx: &PageContext,
    page: &NodePage,
    view_mode: &str,
    resources: &[(String, Option<crate::oembed::Resource>)],
) -> Result<PhpArray, PageError> {
    let id = page.node.id().unwrap_or(0);
    let object = media_object(page);
    let display = render_display(ctx, page, view_mode);
    let env = PageEnvironment::new(page, ctx);
    let cache = rupal_field::formatter::entity_view_cache(
        "media",
        id,
        view_mode,
        ctx.module_exists("layout_builder"),
    );
    let mut build = PhpArray::new();
    build.insert("#media", object.clone());
    build.insert("#view_mode", Value::str(view_mode));
    build.insert("#cache", Value::Array(cache));
    build.insert("#theme", Value::str("media"));
    // EntityViewBuilder::addContextualLinks(): the canonical route
    // (`/media/{media}/edit`) with the changed time.
    {
        let mut params = PhpArray::new();
        params.insert("media", Value::Int(id));
        let mut metadata = PhpArray::new();
        metadata.insert("changed", Value::str(&value(page, "changed", "value")));
        let mut link = PhpArray::new();
        link.insert("route_parameters", Value::Array(params));
        link.insert("metadata", Value::Array(metadata));
        let mut contextual = PhpArray::new();
        contextual.insert("media", Value::Array(link));
        build.insert("#contextual_links", Value::Array(contextual));
    }
    for c in &display.components {
        let element = if c.formatter.as_deref() == Some("oembed") {
            oembed_field(ctx, page, &env, &object, c, view_mode, resources)?
        } else {
            field_element(&env, &object, c, view_mode)?
        };
        let Some(mut element) = element else {
            continue;
        };
        if !element.is_empty() {
            element.insert("#weight", c.weight.clone());
        }
        build.insert(c.name.as_str(), Value::Array(element));
    }
    Ok(build)
}

/// The `oembed` field: the field wrapper of `FormatterBase::view()` (built
/// as for the `string` formatter) with the iframes of
/// `OEmbedFormatter::viewElements()` as items. An item whose resource
/// cannot be fetched renders nothing.
fn oembed_field(
    ctx: &PageContext,
    page: &NodePage,
    env: &PageEnvironment<'_>,
    object: &Value,
    c: &rupal_field::entity_view::DisplayComponent,
    view_mode: &str,
    resources: &[(String, Option<crate::oembed::Resource>)],
) -> Result<Option<PhpArray>, PageError> {
    let mut text = c.clone();
    text.formatter = Some("string".into());
    text.settings = arr(&[("link_to_entity", Value::Bool(false))]);
    let Some(mut element) = field_element(env, object, &text, view_mode)? else {
        return Ok(None);
    };
    if element.is_empty() {
        return Ok(Some(element));
    }
    element.insert("#formatter", Value::str("oembed"));
    let url = value(page, &c.name, "value");
    let resource = resources
        .iter()
        .find(|(u, _)| *u == url)
        .and_then(|(_, r)| r.as_ref());
    match resource {
        Some(r) => {
            element.insert(0, Value::Array(oembed_item(ctx, &c.settings, &url, r)?));
        }
        None => {
            element.remove(0);
        }
    }
    Ok(Some(element))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod oembed_tests {
    use super::*;

    const LINK: &[u8] = include_bytes!("../tests/fixtures/oembed/link-example.json");
    const PHOTO: &[u8] = include_bytes!("../tests/fixtures/oembed/photo-example.json");

    #[test]
    fn link_and_photo_resources_like_the_oembed_formatter() {
        let link = crate::oembed::Resource::from_json(LINK).unwrap();
        let el = link_or_photo("https://links.example.com/articles/42", &link, "lazy").unwrap();
        assert_eq!(el.get("#type"), Some(&Value::str("link")));
        assert_eq!(
            el.get("#title"),
            Some(&Value::str("An article about the oEmbed format"))
        );
        let url = rupal_theme::values::url_from_value(el.get("#url").unwrap()).unwrap();
        assert_eq!(
            url.target,
            rupal_routing::UrlTarget::Unrouted {
                uri: "https://links.example.com/articles/42".into(),
                external: true
            }
        );
        let photo = crate::oembed::Resource::from_json(PHOTO).unwrap();
        let el = link_or_photo("https://photos.example.com/photos/7", &photo, "eager").unwrap();
        assert_eq!(el.get("#theme"), Some(&Value::str("image")));
        assert_eq!(
            el.get("#uri"),
            Some(&Value::str("http://172.17.0.1:8515/photos/7.png"))
        );
        assert_eq!(el.get("#width"), Some(&Value::Int(240)));
        assert_eq!(el.get("#height"), Some(&Value::Int(160)));
        assert!(!el.contains_key("#cache"));
        let mut video = photo.clone();
        video.kind = "video".into();
        assert!(link_or_photo("https://x", &video, "lazy").is_none());
    }
}
