//! The assets of a page in a Drupal theme: `HtmlResponseAttachmentsProcessor`
//! with Drupal's libraries (`*.libraries.yml` of the docroot), aggregates,
//! `drupalSettings` and fonts.

use rupal_asset::{AssetKind, AssetResolver, AttachedAssets, CssAsset, JsItem};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::{Element, Renderer};
use rupal_template::library_map::core as lib;

use crate::context::PageContext;
use crate::error::PageError;
use crate::render::{permissions_hash, push, render_error, replace_in_strings, stdclass};

use super::LegacyAssets;

impl LegacyAssets {
    /// The `styles`, `scripts` and `scripts_bottom` variables of the page
    /// and the font preload links (`html_head_link`).
    ///
    /// # Errors
    ///
    /// Asset resolution errors.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn page_variables(
        &self,
        ctx: &PageContext,
        renderer: &Renderer,
        libraries: Vec<String>,
        csrf: Option<Value>,
        placeholders: &PhpArray,
        attached: &mut PhpArray,
        variables: &mut Vec<(&'static str, Element)>,
    ) -> Result<(), PageError> {
        let mut settings = match attached.get("drupalSettings") {
            Some(Value::Array(s)) => s.clone(),
            _ => PhpArray::new(),
        };
        if let Some(Value::Array(csrf)) = csrf {
            for (placeholder, path) in csrf.iter() {
                let placeholder =
                    String::from_utf8_lossy(&placeholder.to_php_string()).into_owned();
                let mut args = PhpArray::new();
                args.push(path.clone());
                let mut callback = PhpArray::new();
                callback.push(Value::str(crate::CSRF_TOKEN_PLACEHOLDER));
                callback.push(Value::Array(args));
                let mut builder = PhpArray::new();
                builder.insert("#lazy_builder", Value::Array(callback));
                let mut el = Element::from_php(&builder).map_err(render_error)?;
                let token = renderer
                    .render_in_isolation(&mut el)
                    .await
                    .map_err(render_error)?;
                replace_in_strings(&mut settings, &placeholder, &token);
            }
        }
        let assets = AttachedAssets {
            libraries,
            already_loaded: Vec::new(),
            settings,
        };
        let resolver = AssetResolver::new(&self.discovery);
        let qs = &ctx.config.asset_query_string;
        // system.performance css.preprocess / js.preprocess: aggregated groups get their lazy aggregate URL.
        let preprocess = |kind: &str| {
            ctx.config
                .value("system.performance", &[kind, "preprocess"])
                .is_some_and(|v| !rupal_render::markup::php_empty(v))
        };
        let aggregate = rupal_asset::AggregateContext {
            docroot: self.docroot.clone(),
            hash_salt: ctx.config.hash_salt.as_bytes().to_vec(),
            theme: ctx.theme.clone(),
            language: ctx.request.language.interface.clone(),
            assets_url: ctx.config.assets_url.clone(),
        };

        if placeholders.contains_key("styles") {
            let css = if preprocess("css") {
                resolver.css_assets_optimized(&assets, &aggregate)?
            } else {
                resolver.css_assets(&assets)?
            };
            variables.push(("styles", css_elements(&css, qs)?));
        }
        if placeholders.contains_key("scripts") || placeholders.contains_key("scripts_bottom") {
            let theme_token = theme_token(ctx, renderer).await?;
            let mut js = if preprocess("js") {
                resolver.js_assets_optimized(&assets, &aggregate)?
            } else {
                resolver.js_assets(&assets)?
            };
            for item in js.header.iter_mut().chain(js.footer.iter_mut()) {
                if let JsItem::Settings(s) = item {
                    js_settings_alter(ctx, s, &resolver, &assets, theme_token.as_deref())?;
                }
            }
            variables.push(("scripts", js_elements(&js.header, qs)?));
            variables.push(("scripts_bottom", js_elements(&js.footer, qs)?));
        }

        // Fonts with preload become `<link rel="preload">` elements.
        let fonts = resolver.libraries_to_load(&assets, Some("fonts"))?;
        for library in fonts {
            let Some(def) = self.discovery.library(&library)? else {
                continue;
            };
            for font in &def.fonts {
                if font
                    .options
                    .get("preload")
                    .is_none_or(rupal_render::markup::php_empty)
                {
                    continue;
                }
                let ext = font.data.rsplit('.').next().unwrap_or_default();
                let mut link = PhpArray::new();
                link.insert("href", Value::str(&file_url(&font.data)));
                link.insert("rel", Value::str("preload"));
                link.insert("as", Value::str("font"));
                link.insert("type", Value::str(&format!("font/{ext}")));
                link.insert("crossorigin", Value::str("anonymous"));
                let mut item = PhpArray::new();
                item.push(Value::Array(link));
                item.push(Value::Bool(false));
                push(attached, "html_head_link", Value::Array(item));
            }
        }
        Ok(())
    }
}

/// `file_url_generator->generateString()` for a path below the docroot.
fn file_url(path: &str) -> String {
    if path.contains("://") || path.starts_with("//") {
        return path.to_owned();
    }
    format!(
        "/{}",
        rupal_component::url_helper::encode_path(path.trim_start_matches('/'))
    )
}

fn html_tag(tag: &str, attrs: PhpArray, value: Option<Value>) -> Result<Element, PageError> {
    let mut a = PhpArray::new();
    a.insert("#type", Value::str("html_tag"));
    a.insert("#tag", Value::str(tag));
    a.insert("#attributes", Value::Array(attrs));
    if let Some(v) = value {
        a.insert("#value", v);
    }
    Ok(Element::from_php(&a)?)
}

/// The `#attributes` of one `<link>` of `CssCollectionRenderer::render()`:
/// aggregates (`preprocessed`) keep their URL, other files get the asset
/// query string.
pub(crate) fn css_link_attributes(asset: &CssAsset, qs: &str) -> PhpArray {
    let mut attrs = PhpArray::new();
    attrs.insert("rel", Value::str("stylesheet"));
    attrs.insert("media", asset.media.clone());
    let href = match asset.kind {
        AssetKind::External => asset.data.clone(),
        _ if asset.options.contains_key("preprocessed") => asset.data.clone(),
        _ => {
            let sep = if asset.data.contains('?') { '&' } else { '?' };
            format!("{}{sep}{qs}", file_url(&asset.data))
        }
    };
    attrs.insert("href", Value::str(&href));
    if let Some(Value::Array(extra)) = asset.options.get("attributes") {
        for (k, v) in extra.iter() {
            if !attrs.contains_key(k.clone()) {
                attrs.insert(k.clone(), v.clone());
            }
        }
    }
    attrs
}

/// `CssCollectionRenderer::render()`.
fn css_elements(css: &[CssAsset], qs: &str) -> Result<Element, PageError> {
    let mut list = Element::new();
    for asset in css {
        list.push_child(html_tag("link", css_link_attributes(asset, qs), None)?);
    }
    Ok(list)
}

/// The `#attributes` of one `<script>` file of `JsCollectionRenderer::render()`.
pub(crate) fn js_script_attributes(
    asset: &rupal_asset::JsAsset,
    qs: &str,
) -> Result<PhpArray, PageError> {
    let mut attrs = PhpArray::new();
    let src = match asset.kind {
        AssetKind::External => asset.data.clone(),
        _ if asset.options.contains_key("preprocessed") => asset.data.clone(),
        _ => {
            let version = asset
                .options
                .get("version")
                .map(crate::context::php_text)
                .unwrap_or_default();
            let query = if version == "-1" || version.is_empty() {
                qs.to_owned()
            } else {
                format!("v={version}")
            };
            let cache = asset
                .options
                .get("cache")
                .is_none_or(|v| !rupal_render::markup::php_empty(v));
            if !cache {
                return Err(PageError::NotImplemented(
                    "JS asset with cache FALSE".into(),
                ));
            }
            let sep = if asset.data.contains('?') { '&' } else { '?' };
            format!("{}{sep}{query}", file_url(&asset.data))
        }
    };
    attrs.insert("src", Value::str(&src));
    if let Some(Value::Array(extra)) = asset.options.get("attributes") {
        for (k, v) in extra.iter() {
            if !attrs.contains_key(k.clone()) {
                attrs.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(attrs)
}

/// `JsCollectionRenderer::render()`.
fn js_elements(items: &[JsItem], qs: &str) -> Result<Element, PageError> {
    let mut list = Element::new();
    for item in items {
        match item {
            JsItem::Settings(settings) => {
                let mut attrs = PhpArray::new();
                attrs.insert("type", Value::str("application/json"));
                attrs.insert("data-drupal-selector", Value::str("drupal-settings-json"));
                let json = crate::json::encode(&Value::Array(settings.clone()));
                list.push_child(html_tag(
                    "script",
                    attrs,
                    Some(rupal_render::markup::markup_value(&json)),
                )?);
            }
            JsItem::File(asset) => {
                let attrs = js_script_attributes(asset, qs)?;
                list.push_child(html_tag("script", attrs, Some(Value::str("")))?);
            }
        }
    }
    Ok(list)
}

/// `hook_js_settings_alter()` of system and user (module order).
/// `\Drupal::csrfToken()->get($active_theme_key)` when the active theme is
/// not the default theme (`system_js_settings_alter()`), rendered by the
/// CSRF token lazy builder of the request (the session's token); `None`
/// for the default theme.
async fn theme_token(ctx: &PageContext, renderer: &Renderer) -> Result<Option<String>, PageError> {
    let default_theme = ctx
        .config
        .string("system.theme", &["default"])
        .unwrap_or_default();
    if ctx.theme == default_theme {
        return Ok(None);
    }
    let mut args = PhpArray::new();
    args.push(Value::str(&ctx.theme));
    let mut callback = PhpArray::new();
    callback.push(Value::str(crate::CSRF_TOKEN_PLACEHOLDER));
    callback.push(Value::Array(args));
    let mut builder = PhpArray::new();
    builder.insert("#lazy_builder", Value::Array(callback));
    let mut el = Element::from_php(&builder).map_err(render_error)?;
    let token = renderer
        .render_in_isolation(&mut el)
        .await
        .map_err(render_error)?;
    Ok(Some(token))
}

/// `theme_token`: the CSRF token of the active theme when it is not the
/// default theme ([`theme_token`]); `None` for a non-default theme answers
/// 501 (the AJAX responses).
pub(crate) fn js_settings_alter(
    ctx: &PageContext,
    settings: &mut PhpArray,
    resolver: &AssetResolver<'_>,
    assets: &AttachedAssets,
    theme_token: Option<&str>,
) -> Result<(), PageError> {
    // system_js_settings_alter().
    let mut path = match settings.get("path") {
        Some(Value::Array(p)) => p.clone(),
        _ => PhpArray::new(),
    };
    let mut path_settings: Vec<(&str, Value)> = vec![
        ("baseUrl", Value::str("/")),
        ("pathPrefix", Value::str(&ctx.request.language.path_prefix)),
        ("currentPath", Value::str(&ctx.request.main_internal_path)),
        ("currentPathIsAdmin", Value::Bool(ctx.request.main_is_admin)),
        ("isFront", Value::Bool(ctx.request.is_front)),
        ("currentLanguage", Value::str(&ctx.request.language.url)),
    ];
    if !ctx.request.query.is_empty() {
        // `$request->query->all()` (parsed like parse_str()), ksort()ed.
        let mut parsed = ctx.request.query_array();
        for (k, v) in &ctx.request.query_set {
            parsed.insert(k.as_str(), v.clone());
        }
        let mut q: Vec<(ArrayKey, Value)> =
            parsed.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        q.sort_by_key(|a| a.0.to_php_string());
        let mut obj = PhpArray::new();
        for (k, v) in q {
            obj.insert(k, v);
        }
        path_settings.push(("currentQuery", stdclass(obj)));
    }
    for (k, v) in path_settings {
        if path.get(k).is_none_or(|x| matches!(x, Value::Null)) {
            path.insert(k, v);
        }
    }
    // `$settings['path']` keeps its position when it exists.
    settings.insert("path", Value::Array(path));
    if settings
        .get("pluralDelimiter")
        .is_none_or(|x| matches!(x, Value::Null))
    {
        settings.insert("pluralDelimiter", Value::str("\u{3}"));
    }
    let loaded = if settings.contains_key("ajaxPageState") {
        Vec::new()
    } else {
        resolver.libraries_with_dependencies(&assets.already_loaded)?
    };
    if settings.contains_key("ajaxPageState")
        || loaded
            .iter()
            .any(|l| l == lib::DRUPAL_AJAX || l == lib::DRUPAL_HTMX)
    {
        // system_js_settings_build(): the active theme; system_js_settings_alter():
        // the theme token (only for a theme other than the default one) and
        // the minimal library list (compressed by the resolver afterwards).
        let default_theme = ctx
            .config
            .string("system.theme", &["default"])
            .unwrap_or_default();
        let token = match theme_token {
            _ if ctx.theme == default_theme => None,
            Some(t) => Some(t),
            None => {
                return Err(PageError::NotImplemented(
                    "ajaxPageState theme_token".into(),
                ));
            }
        };
        let mut state = match settings.get("ajaxPageState") {
            Some(Value::Array(s)) => s.clone(),
            _ => PhpArray::new(),
        };
        state.insert("theme", Value::str(&ctx.theme));
        if let Some(token) = token {
            state.insert("theme_token", Value::str(token));
        }
        let libraries = resolver
            .ajax_page_state_libraries(assets)
            .map_err(|e| PageError::Setup(e.to_string()))?;
        // AssetResolver::getJsAssets(): the list is compressed after the
        // alter hooks (UrlHelper::compressQueryParameter()).
        state.insert(
            "libraries",
            Value::str(&rupal_component::url_helper::compress_query_parameter(
                libraries.as_bytes(),
            )),
        );
        settings.insert("ajaxPageState", Value::Array(state));
    }
    // user_js_settings_alter().
    let mut user = match settings.get("user") {
        Some(Value::Array(u)) => u.clone(),
        _ => PhpArray::new(),
    };
    // AccountInterface::id(): an int for the anonymous user, the string
    // loaded from the database for a logged-in user.
    user.insert(
        "uid",
        if ctx.account.is_authenticated() {
            Value::str(&ctx.account.uid.to_string())
        } else {
            Value::Int(0)
        },
    );
    user.insert("permissionsHash", Value::str(&permissions_hash(ctx)));
    settings.insert("user", Value::Array(user));
    Ok(())
}
