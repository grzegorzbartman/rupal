//! Rupal port of the Drupal core module `image`, view part (milestone M2, `docs/guides/modules/node.md`).
//!
//! - [`ImageStyle`]: `image.style.*` config: `buildUri()`, `buildUrl()`
//!   (with the `itok` token of `getPathToken()`: an HMAC with the site's
//!   private key and hash salt), `transformDimensions()`,
//!   `getDerivativeExtension()`, and [`ImageStyle::create_derivative`]
//!   (the effects on the [`toolkit`]).
//! - [`derivative`]: the `image.style_public` route
//!   (`ImageStyleDownloadController::deliver()`).
//! - Preprocess callbacks: `ImageThemeHooks::preprocessImageFormatter()`,
//!   `preprocessImageStyle()`, and core's `ImagePreprocess::preprocessImage()`.

rupal_hook::module!("image");

pub mod admin;
pub mod delete;
pub mod derivative;
pub mod help;

pub use rupal_module_file::{SAMPLE_IMAGE, sample_image};
pub mod hook_theme;
pub mod toolkit;
pub mod widget;

use std::sync::Arc;

use rupal_page::PageContext;
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::values::attribute_array;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "image";

/// The URL path of public files of the request's settings
/// (`$settings['file_public_path']`, default `sites/default/files`; for an
/// absolute public path the path of `file_public_base_url`,
/// `Settings::public_files_url_path()`).
fn public_path() -> String {
    rupal_kernel::RequestContext::with(|c| {
        c.settings.public_files_url_path().unwrap_or_else(|| {
            c.settings
                .public_files()
                .to_string_lossy()
                .trim_matches('/')
                .to_owned()
        })
    })
    .unwrap_or_else(|| "sites/default/files".to_owned())
}

pub(crate) fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

pub(crate) fn number(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Int(i) => Some(*i),
        Value::Float(f) => Some(*f as i64),
        Value::String(s) => String::from_utf8_lossy(s)
            .trim()
            .parse::<f64>()
            .ok()
            .map(|f| f as i64),
        _ => None,
    }
}

/// One image effect of a style.
#[derive(Debug, Clone)]
struct Effect {
    id: String,
    weight: i64,
    data: PhpArray,
}

/// An image style (`image.style.<name>`).
#[derive(Debug, Clone)]
pub struct ImageStyle {
    /// `id()`.
    pub name: String,
    effects: Vec<Effect>,
}

/// `Image::scaleDimensions()`.
fn scale_dimensions(
    dims: &mut (Option<i64>, Option<i64>),
    width: Option<i64>,
    height: Option<i64>,
    upscale: bool,
) -> bool {
    let (Some(w0), Some(h0)) = *dims else {
        return false;
    };
    if w0 == 0 {
        return false;
    }
    let aspect = h0 as f64 / w0 as f64;
    let (mut width, mut height) = (width.unwrap_or(0), height.unwrap_or(0));
    if (width != 0 && height == 0)
        || (width != 0 && height != 0 && aspect < height as f64 / width as f64)
    {
        height = (width as f64 * aspect).round() as i64;
    } else {
        width = (height as f64 / aspect).round() as i64;
    }
    if !upscale && (width >= w0 || height >= h0) {
        return false;
    }
    *dims = (Some(width), Some(height));
    true
}

impl ImageStyle {
    /// The style from its config object.
    pub fn from_config(name: &str, data: &PhpArray) -> Self {
        let mut effects: Vec<Effect> = match data.get("effects") {
            Some(Value::Array(e)) => e
                .iter()
                .filter_map(|(_, v)| match v {
                    Value::Array(e) => Some(Effect {
                        id: text(e.get("id")),
                        weight: number(e.get("weight")).unwrap_or(0),
                        data: match e.get("data") {
                            Some(Value::Array(d)) => d.clone(),
                            _ => PhpArray::new(),
                        },
                    }),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        // ImageEffectPluginCollection: sorted by weight (stable).
        effects.sort_by_key(|e| e.weight);
        Self {
            name: name.to_owned(),
            effects,
        }
    }

    /// `getDerivativeExtension()`.
    pub fn derivative_extension(&self, extension: &str) -> String {
        let mut ext = extension.to_owned();
        for e in &self.effects {
            match e.id.as_str() {
                "image_convert" => ext = text(e.data.get("extension")).to_lowercase(),
                // GD on the reference site supports AVIF.
                "image_convert_avif" => ext = "avif".into(),
                _ => {}
            }
        }
        ext
    }

    /// `addExtension()`.
    fn add_extension(&self, path: &str) -> String {
        let file = path.rsplit('/').next().unwrap_or(path);
        let original = file.rsplit_once('.').map_or("", |(_, e)| e);
        let ext = self.derivative_extension(original);
        if ext != original {
            format!("{path}.{ext}")
        } else {
            path.to_owned()
        }
    }

    /// `buildUri()`: `public://styles/<style>/<scheme>/<target>[.ext]`.
    pub fn build_uri(&self, uri: &str) -> String {
        let (scheme, target) = uri.split_once("://").unwrap_or(("public", uri));
        // The derivative of a source in a writable scheme other than the
        // default inherits the scheme: `private` when the private stream
        // wrapper exists (`file_private_path`); others, and `private`
        // without a private path (no wrapper class), use `public`.
        let private_wrapper =
            rupal_kernel::RequestContext::with(|c| c.settings.file_private_path.is_some())
                .unwrap_or(false);
        let derivative_scheme = if scheme == "private" && private_wrapper {
            "private"
        } else {
            "public"
        };
        self.add_extension(&format!(
            "{derivative_scheme}://styles/{}/{scheme}/{target}",
            self.name
        ))
    }

    /// `getPathToken()`.
    pub fn path_token(&self, uri: &str, private_key: &str, hash_salt: &str) -> String {
        let data = format!("{}:{}", self.name, self.add_extension(uri));
        let key = format!("{private_key}{hash_salt}");
        rupal_component::crypt::hmac_base64(data.as_bytes(), key.as_bytes())
            .chars()
            .take(8)
            .collect()
    }

    /// `buildUrl()` as a root-relative URL (`FileUrlGenerator::
    /// generateString()` of the absolute URL in `preprocessImage()`).
    pub fn build_url(&self, uri: &str, private_key: &str, hash_salt: &str) -> String {
        let derivative = self.build_uri(uri);
        // A private derivative: `PrivateStream::getExternalUrl()`, the
        // `system.private_file_download` route (`/system/files/...`).
        let (base, target) = match derivative.strip_prefix("private://") {
            Some(target) => ("system/files".to_owned(), target),
            None => (
                public_path(),
                derivative.strip_prefix("public://").unwrap_or(&derivative),
            ),
        };
        let mut q = PhpArray::new();
        q.insert(
            "itok",
            Value::str(&self.path_token(uri, private_key, hash_salt)),
        );
        format!(
            "/{}/{}?{}",
            base,
            rupal_component::url_helper::encode_path(target),
            rupal_component::url_helper::build_query(&q)
        )
    }

    /// `transformDimensions()` (scale, resize, crop, scale and crop; other
    /// effects keep the dimensions).
    pub fn transform_dimensions(&self, dims: &mut (Option<i64>, Option<i64>)) {
        for e in &self.effects {
            let w = number(e.data.get("width"));
            let h = number(e.data.get("height"));
            match e.id.as_str() {
                "image_scale" => {
                    if dims.0.is_some_and(|x| x != 0) && dims.1.is_some_and(|x| x != 0) {
                        let upscale = e
                            .data
                            .get("upscale")
                            .is_some_and(rupal_typed_data::php::to_bool);
                        scale_dimensions(dims, w, h, upscale);
                    }
                }
                "image_resize" | "image_crop" | "image_scale_and_crop" => {
                    *dims = (w, h);
                }
                "image_rotate" | "image_desaturate" | "image_convert" | "image_convert_avif" => {}
                _ => {}
            }
        }
    }
}

/// `Image::getKeywordOffset()`.
fn keyword_offset(anchor: &str, current: i64, new: i64) -> Result<i64, toolkit::ToolkitError> {
    match anchor {
        "bottom" | "right" => Ok(current - new),
        "center" => Ok((current as f64 / 2.0 - new as f64 / 2.0).round() as i64),
        "top" | "left" => Ok(0),
        other => Err(toolkit::ToolkitError::InvalidArgument(format!(
            "anchor {other}"
        ))),
    }
}

fn float(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => String::from_utf8_lossy(s).trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
    .filter(|f| *f != 0.0)
}

impl ImageStyle {
    /// One effect's `applyEffect()`.
    fn apply_effect(
        e: &Effect,
        image: &mut toolkit::ToolkitImage,
    ) -> Result<(), toolkit::ToolkitError> {
        let d = &e.data;
        let int = |k: &str| number(d.get(k)).unwrap_or(0);
        let anchor = || {
            let a = text(d.get("anchor"));
            let (x, y) = a.split_once('-').unwrap_or((a.as_str(), ""));
            (x.to_owned(), y.to_owned())
        };
        match e.id.as_str() {
            "image_scale" => image.scale(
                float(d.get("width")),
                float(d.get("height")),
                d.get("upscale").is_some_and(rupal_typed_data::php::to_bool),
            ),
            "image_resize" => image.resize(
                float(d.get("width")).unwrap_or(0.0),
                float(d.get("height")).unwrap_or(0.0),
            ),
            "image_crop" => {
                let (ax, ay) = anchor();
                let x = keyword_offset(&ax, i64::from(image.width()), int("width"))?;
                let y = keyword_offset(&ay, i64::from(image.height()), int("height"))?;
                image.crop(
                    x as f64,
                    y as f64,
                    float(d.get("width")),
                    float(d.get("height")),
                )
            }
            "image_scale_and_crop" => {
                let (w, h) = (int("width"), int("height"));
                if image.width() == 0 || image.height() == 0 {
                    return Err(toolkit::ToolkitError::InvalidArgument("empty image".into()));
                }
                let scale =
                    (w as f64 / f64::from(image.width())).max(h as f64 / f64::from(image.height()));
                let (ax, ay) = anchor();
                let x = keyword_offset(&ax, (f64::from(image.width()) * scale).round() as i64, w)?;
                let y = keyword_offset(&ay, (f64::from(image.height()) * scale).round() as i64, h)?;
                image.scale_and_crop(x, y, w, h)
            }
            "image_desaturate" => {
                image.desaturate();
                Ok(())
            }
            "image_rotate" => {
                if d.get("random").is_some_and(rupal_typed_data::php::to_bool) {
                    return Err(toolkit::ToolkitError::Unsupported("random rotation".into()));
                }
                image.rotate(float(d.get("degrees")).unwrap_or(0.0))
            }
            "image_convert" => image.convert(&text(d.get("extension"))),
            // GD on the reference site supports AVIF, so does the toolkit.
            "image_convert_avif" => image.convert("avif"),
            other => Err(toolkit::ToolkitError::Unsupported(format!(
                "image effect {other}"
            ))),
        }
    }

    /// `createDerivative()` on the bytes of the original image: the effects
    /// in weight order, then `save()`. Like PHP, a failing effect (invalid
    /// arguments) is skipped; an effect the toolkit does not have is an
    /// error.
    ///
    /// # Errors
    ///
    /// A source the toolkit cannot load, an unsupported effect, an encoder
    /// error.
    pub fn create_derivative(
        &self,
        source: &[u8],
        jpeg_quality: u8,
    ) -> Result<(Vec<u8>, toolkit::ImageType), toolkit::ToolkitError> {
        let image = self.derivative_image(source)?;
        Ok((image.save(jpeg_quality)?, image.image_type()))
    }

    /// The image after the effects, before `save()` (for tests that
    /// compare pixels).
    ///
    /// # Errors
    ///
    /// As [`ImageStyle::create_derivative`].
    pub fn derivative_image(
        &self,
        source: &[u8],
    ) -> Result<toolkit::ToolkitImage, toolkit::ToolkitError> {
        let mut image = toolkit::ToolkitImage::load(source)?;
        for e in &self.effects {
            match Self::apply_effect(e, &mut image) {
                Ok(()) | Err(toolkit::ToolkitError::InvalidArgument(_)) => {}
                Err(err) => return Err(err),
            }
        }
        Ok(image)
    }
}

/// The image style `name` from the page config.
pub fn style(ctx: &PageContext, name: &str) -> Option<ImageStyle> {
    ctx.config
        .get(&format!("image.style.{name}"))
        .map(|d| ImageStyle::from_config(name, d))
}

fn attrs(v: &PhpArray, key: &str) -> PhpArray {
    v.get(key).and_then(attribute_array).unwrap_or_default()
}

/// The link of `image-formatter.html.twig` (`{{ link(image, url) }}`):
/// Rupal's Twig `link()` has no URL generator, so the preprocess wraps the
/// image in the `<a>` that `LinkGenerator::generate()` makes (`href`, the
/// URL's attributes, `hreflang` of its language) and clears `url`; the
/// template then prints `{{ image }}` with the same bytes. Also the link of
/// `responsive-image-formatter.html.twig`.
pub fn link_image(v: &mut PhpArray, image: &mut PhpArray, ctx: Option<&PageContext>) {
    let Some(url) = v.get("url").and_then(rupal_theme::values::url_from_value) else {
        return;
    };
    let href = match (&url.target, ctx.and_then(|c| c.menu.as_ref())) {
        (rupal_routing::UrlTarget::Route { .. }, Some(menu)) => {
            let host = ctx.map(|c| c.request.host.clone()).unwrap_or_default();
            rupal_routing::UrlGenerator::new(
                &menu.routes,
                rupal_routing::UrlContext::root("http", &host),
            )
            .to_string(&url)
            .ok()
            .map(|g| g.url)
        }
        (rupal_routing::UrlTarget::Unrouted { uri, .. }, _) => Some(
            uri.strip_prefix("base:")
                .map_or_else(|| uri.clone(), |p| format!("/{p}")),
        ),
        _ => None,
    };
    let Some(href) = href else {
        return;
    };
    let mut attrs = PhpArray::new();
    attrs.insert("href", Value::str(&href));
    if let Some(Value::Array(a)) = url.options.get("attributes") {
        for (k, x) in a.iter() {
            attrs.insert(k.clone(), x.clone());
        }
    }
    if let Some(lang) = url.options.get("language").and_then(Value::as_str)
        && !attrs.contains_key("hreflang")
    {
        attrs.insert("hreflang", Value::str(lang));
    }
    let mut open = String::from("<a");
    for (k, x) in attrs.iter() {
        open.push_str(&format!(
            " {}=\"{}\"",
            String::from_utf8_lossy(&k.to_php_string()),
            rupal_component::html::escape(&text(Some(x)))
        ));
    }
    open.push('>');
    image.insert("#prefix", rupal_render::markup::markup_value(&open));
    image.insert("#suffix", rupal_render::markup::markup_value("</a>"));
    v.insert("url", Value::Null);
}

/// `ImageThemeHooks::preprocessImageFormatter()`.
pub fn preprocess_image_formatter(v: &mut PhpArray) {
    preprocess_image_formatter_with(v, None);
}

/// [`preprocess_image_formatter`] with the page (URL generation of the
/// link).
pub fn preprocess_image_formatter_with(v: &mut PhpArray, ctx: Option<&PageContext>) {
    let style = text(v.get("image_style"));
    let mut image = PhpArray::new();
    if style.is_empty() {
        image.insert("#theme", Value::str("image"));
    } else {
        image.insert("#theme", Value::str("image_style"));
        image.insert("#style_name", Value::str(&style));
    }
    image.insert("#attributes", Value::Array(attrs(v, "attributes")));
    let item = match v.get("item") {
        Some(Value::Array(i)) => i.clone(),
        _ => PhpArray::new(),
    };
    if let Some(title) = item.get("title")
        && !matches!(title, Value::Null)
        && !text(Some(title)).is_empty()
    {
        image.insert("#title", title.clone());
    }
    image.insert("#uri", item.get("uri").cloned().unwrap_or(Value::Null));
    for key in ["width", "height", "alt"] {
        image.insert(
            format!("#{key}").as_str(),
            item.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    link_image(v, &mut image, ctx);
    v.insert("image", Value::Array(image));
}

/// `ImageThemeHooks::preprocessImageStyle()`.
pub fn preprocess_image_style(v: &mut PhpArray, ctx: &PageContext) {
    let name = text(v.get("style_name"));
    let uri = text(v.get("uri"));
    let mut dims = (number(v.get("width")), number(v.get("height")));
    let st = style(ctx, &name);
    if let Some(s) = &st {
        s.transform_dimensions(&mut dims);
    }
    let int_or_null = |x: Option<i64>| x.map_or(Value::Null, Value::Int);
    let mut image = PhpArray::new();
    image.insert("#theme", Value::str("image"));
    image.insert("#width", int_or_null(dims.0));
    image.insert("#height", int_or_null(dims.1));
    image.insert("#attributes", Value::Array(attrs(v, "attributes")));
    image.insert("#style_name", Value::str(&name));
    match &st {
        Some(s) => {
            image.insert(
                "#uri",
                Value::str(&s.build_url(&uri, &ctx.config.private_key, &ctx.config.hash_salt)),
            );
        }
        None => {
            image.insert("#uri", Value::str(&uri));
            image.insert("#access", Value::Bool(false));
        }
    }
    if v.contains_key("alt") {
        image.insert("#alt", v.get("alt").cloned().unwrap_or(Value::Null));
    }
    if v.contains_key("title") {
        image.insert("#title", v.get("title").cloned().unwrap_or(Value::Null));
    }
    v.insert("image", Value::Array(image));
}

/// `FileUrlGenerator::generateString()` of a `public://` URI (a
/// root-relative URL); a shipped file (a path without a scheme, such as
/// `core/misc/icons/73b355/check.svg`) gets the base path `/`; other URIs
/// (URLs, root-relative paths) are returned as they are.
pub fn file_url(uri: &str) -> String {
    match uri.strip_prefix("public://") {
        Some(target) => format!(
            "/{}/{}",
            public_path(),
            rupal_component::url_helper::encode_path(target)
        ),
        None if !uri.is_empty()
            && !uri.contains("://")
            && !uri.starts_with('/')
            && !uri.starts_with("data:") =>
        {
            format!("/{}", rupal_component::url_helper::encode_path(uri))
        }
        None => uri.to_owned(),
    }
}

/// `ImagePreprocess::preprocessImage()` (no `srcset`; URIs are root-relative
/// URLs or `public://` URIs).
pub fn preprocess_image(v: &mut PhpArray) {
    let mut a = attrs(v, "attributes");
    let uri = text(v.get("uri"));
    if !uri.is_empty() {
        a.insert("src", Value::str(&file_url(&uri)));
    }
    for key in ["width", "height", "alt", "title", "sizes"] {
        if let Some(x) = v.get(key)
            && !matches!(x, Value::Null)
            && !a.contains_key(key)
        {
            a.insert(key, x.clone());
        }
    }
    let set = |k: &str| v.get(k).is_some_and(|x| !matches!(x, Value::Null));
    if set("width") && set("height") && !a.contains_key("loading") {
        a.insert("loading", Value::str("lazy"));
    }
    v.insert("attributes", Value::Array(a));
}

/// Registers the image preprocess callbacks.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    let link_ctx = Arc::clone(&ctx);
    args.preprocess.register(
        "Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageFormatter",
        move |v, _| preprocess_image_formatter_with(v, Some(&link_ctx)),
    );
    args.preprocess.register(
        "Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageStyle",
        move |v, _| preprocess_image_style(v, &ctx),
    );
    args.preprocess.register(
        "Drupal\\Core\\Theme\\ImagePreprocess:preprocessImage",
        |v, _| preprocess_image(v),
    );
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("image", include_str!("../default_config/image.yml"));

// Update registrations of the module.
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_keeps_small_images() {
        let mut d = (Some(1), Some(1));
        assert!(!scale_dimensions(&mut d, Some(1090), None, false));
        assert_eq!(d, (Some(1), Some(1)));
        let mut d = (Some(2000), Some(1000));
        assert!(scale_dimensions(&mut d, Some(1090), None, false));
        assert_eq!(d, (Some(1090), Some(545)));
    }
}
