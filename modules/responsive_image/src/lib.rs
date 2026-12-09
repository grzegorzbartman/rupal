//! Rupal port of the Drupal core module `responsive_image`, view part
//! (`docs/guides/modules/responsive_image.md`).
//!
//! - The `responsive_image` formatter is in rupal-field
//!   (`ResponsiveImageFormatter::viewElements()`).
//! - [`ResponsiveImageStyle`], the `responsive_image.styles.*` config
//!   (`getKeyedImageStyleMappings()`, the fallback style).
//! - [`breakpoints_by_group`], `BreakpointManager::getBreakpointsByGroup()`
//!   over the `*.breakpoints.yml` files of the enabled modules and the
//!   installed themes (module `breakpoint`).
//! - The preprocess callbacks of `ResponsiveImageThemeHooks`
//!   ([`preprocess_responsive_image_formatter`],
//!   [`preprocess_responsive_image`] with `ResponsiveImageBuilder`) and the
//!   `responsive_image` element type.
//!
//! items without width and height (the
//! file's dimensions, [`file_dimensions`]), a missing style (an empty
//! `<picture>`; the log row is not written), every extension of
//! `MimeTypeMap`, the formatter's `image_link: content`. Not ported (501):
//! `image_link: file` of the formatter.

rupal_hook::module!("responsive_image");

pub mod admin;
pub mod forms;
pub mod hook_theme;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use rupal_module_image::{ImageStyle, style};
use rupal_page::PageContext;
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::values::{attribute_array, attribute_value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "responsive_image";

/// `ResponsiveImageStyleInterface::EMPTY_IMAGE`.
pub const EMPTY_IMAGE: &str = "_empty image_";
/// `ResponsiveImageStyleInterface::ORIGINAL_IMAGE`.
pub const ORIGINAL_IMAGE: &str = "_original image_";

const PREPROCESS_FORMATTER: &str =
    "Drupal\\responsive_image\\Hook\\ResponsiveImageThemeHooks:preprocessResponsiveImageFormatter";
const PREPROCESS_IMAGE: &str =
    "Drupal\\responsive_image\\Hook\\ResponsiveImageThemeHooks:preprocessResponsiveImage";

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn number(v: Option<&Value>) -> Option<i64> {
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

/// PHP `empty()` of a dimension.
fn empty_dim(v: Option<&Value>) -> bool {
    !v.is_some_and(rupal_typed_data::php::to_bool)
}

/// One breakpoint (`Breakpoint` plugin).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakpoint {
    /// The plugin ID (`umami.mobile`).
    pub id: String,
    /// `getMediaQuery()`.
    pub media_query: String,
    /// `getGroup()` (the provider when the file gives none).
    pub group: String,
    /// `getWeight()`.
    pub weight: i64,
    /// `getLabel()` (untranslated).
    pub label: String,
    /// `getMultipliers()`.
    pub multipliers: Vec<String>,
    /// `getProvider()`: the extension that declares it.
    pub provider: String,
}

type BreakpointCache = Mutex<HashMap<Vec<String>, Arc<Vec<Breakpoint>>>>;

/// The breakpoint definitions of `extensions` (enabled modules in module
/// order, then the installed themes), cached per list (`cache.discovery`
/// `breakpoints`). The definitions are Rust declarations.
///
/// # Errors
///
/// None today (the result was an error for an unreadable YAML file).
pub fn breakpoints(extensions: &[String]) -> Result<Arc<Vec<Breakpoint>>, String> {
    static CACHE: OnceLock<BreakpointCache> = OnceLock::new();
    let key = extensions.to_vec();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(c) = cache.lock()
        && let Some(found) = c.get(&key)
    {
        return Ok(Arc::clone(found));
    }
    let mut out: Vec<Breakpoint> = Vec::new();
    for name in extensions {
        let Some(ext) = rupal_extension::find(name) else {
            continue;
        };
        for d in ext.breakpoints {
            let def = d.to_array();
            let group = text(def.get("group"));
            out.retain(|b| b.id != d.id);
            out.push(Breakpoint {
                id: d.id.to_owned(),
                media_query: text(def.get("mediaQuery")),
                group: if group.is_empty() {
                    name.clone()
                } else {
                    group
                },
                weight: number(def.get("weight")).unwrap_or(0),
                label: text(def.get("label")),
                multipliers: match def.get("multipliers") {
                    Some(Value::Array(m)) => m.iter().map(|(_, v)| text(Some(v))).collect(),
                    _ => vec!["1x".to_owned()],
                },
                provider: name.clone(),
            });
        }
    }
    let out = Arc::new(out);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, Arc::clone(&out));
    }
    Ok(out)
}

/// `BreakpointManager::getBreakpointsByGroup()`: sorted by weight (stable).
///
/// # Errors
///
/// See [`breakpoints`].
pub fn breakpoints_by_group(extensions: &[String], group: &str) -> Result<Vec<Breakpoint>, String> {
    let mut out: Vec<Breakpoint> = breakpoints(extensions)?
        .iter()
        .filter(|b| b.group == group)
        .cloned()
        .collect();
    out.sort_by_key(|b| b.weight);
    Ok(out)
}

/// One image style mapping of a breakpoint and multiplier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageMapping {
    /// `image_mapping_type: image_style`.
    ImageStyle(String),
    /// `image_mapping_type: sizes`: `sizes` and `sizes_image_styles`.
    Sizes(String, Vec<String>),
}

/// A responsive image style (`responsive_image.styles.<id>`).
#[derive(Debug, Clone)]
pub struct ResponsiveImageStyle {
    /// `id`.
    pub id: String,
    /// `breakpoint_group`.
    pub breakpoint_group: String,
    /// `fallback_image_style`.
    pub fallback_image_style: String,
    /// `getKeyedImageStyleMappings()`: breakpoint ID → multiplier →
    /// mapping, in config order (empty mappings left out).
    pub keyed_mappings: Vec<(String, Vec<(String, ImageMapping)>)>,
}

impl ResponsiveImageStyle {
    /// The style from its config object.
    pub fn from_config(data: &PhpArray) -> Self {
        let mut keyed: Vec<(String, Vec<(String, ImageMapping)>)> = Vec::new();
        if let Some(Value::Array(mappings)) = data.get("image_style_mappings") {
            for (_, m) in mappings.iter() {
                let Value::Array(m) = m else { continue };
                let mapping = match text(m.get("image_mapping_type")).as_str() {
                    "image_style" => {
                        let s = text(m.get("image_mapping"));
                        (!s.is_empty()).then_some(ImageMapping::ImageStyle(s))
                    }
                    "sizes" => match m.get("image_mapping") {
                        Some(Value::Array(im)) => {
                            let sizes = text(im.get("sizes"));
                            let styles: Vec<String> = match im.get("sizes_image_styles") {
                                Some(Value::Array(s)) => {
                                    s.iter().map(|(_, v)| text(Some(v))).collect()
                                }
                                _ => Vec::new(),
                            };
                            (!sizes.is_empty() && !styles.is_empty())
                                .then_some(ImageMapping::Sizes(sizes, styles))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some(mapping) = mapping else { continue };
                let breakpoint = text(m.get("breakpoint_id"));
                let multiplier = text(m.get("multiplier"));
                let pos = match keyed.iter().position(|(b, _)| *b == breakpoint) {
                    Some(p) => p,
                    None => {
                        keyed.push((breakpoint, Vec::new()));
                        keyed.len() - 1
                    }
                };
                let list = &mut keyed[pos].1;
                match list.iter_mut().find(|(x, _)| *x == multiplier) {
                    Some(slot) => slot.1 = mapping,
                    None => list.push((multiplier, mapping)),
                }
            }
        }
        Self {
            id: text(data.get("id")),
            breakpoint_group: text(data.get("breakpoint_group")),
            fallback_image_style: text(data.get("fallback_image_style")),
            keyed_mappings: keyed,
        }
    }

    /// `ResponsiveImageStyle::load()` from the page config.
    pub fn load(ctx: &PageContext, id: &str) -> Option<Self> {
        if id.is_empty() {
            return None;
        }
        ctx.config
            .get(&format!("responsive_image.styles.{id}"))
            .map(Self::from_config)
    }
}

/// `ResponsiveImageBuilder::getImageDimensions()`.
fn image_dimensions(
    ctx: &PageContext,
    style_name: &str,
    dims: (Option<i64>, Option<i64>),
) -> (Option<i64>, Option<i64>) {
    if style_name == EMPTY_IMAGE {
        return (Some(1), Some(1));
    }
    let mut dims = dims;
    if let Some(s) = style(ctx, style_name) {
        s.transform_dimensions(&mut dims);
    }
    dims
}

/// `ResponsiveImageBuilder::getMimeType()`: `None` (PHP `NULL`) for an
/// extension outside `MimeTypeMap`. A missing image style is PHP's error on
/// `NULL->getDerivativeExtension()` (a 500 page).
fn mime_type(
    ctx: &PageContext,
    style_name: &str,
    extension: &str,
) -> Result<Option<&'static str>, String> {
    let extension = match style_name {
        EMPTY_IMAGE => "gif".to_owned(),
        ORIGINAL_IMAGE => extension.to_owned(),
        name => style(ctx, name)
            .ok_or_else(|| {
                format!(
                    "Call to a member function getDerivativeExtension() on null (image style {name})"
                )
            })?
            .derivative_extension(extension),
    };
    Ok(rupal_file::mime_type_map::mime_type_for_extension(
        &extension,
    ))
}

/// `ImageFactory::get($uri)->getWidth()`/`getHeight()`: the dimensions that
/// the GD toolkit reads from the file (`getimagesize()`); `(None, None)`
/// when the file is missing or not an image that GD reads. The stream
/// wrappers come from the request's settings (`ctx.site_root` is the app
/// root).
#[must_use]
pub fn file_dimensions(ctx: &PageContext, uri: &str) -> (Option<i64>, Option<i64>) {
    use rupal_file::stream_wrapper::StreamWrapperManager;
    let settings =
        rupal_kernel::RequestContext::with(|c| Arc::clone(&c.settings)).unwrap_or_default();
    let wrappers = StreamWrapperManager::from_settings(&settings, &ctx.site_root);
    let path = match StreamWrapperManager::get_scheme(uri) {
        Some(_) => wrappers.realpath(uri),
        None => Some(ctx.site_root.join(uri)),
    };
    path.and_then(|p| std::fs::read(p).ok())
        .and_then(|b| rupal_file::image_info::image_info(&b))
        .map_or((None, None), |i| {
            (Some(i64::from(i.width)), Some(i64::from(i.height)))
        })
}

/// `ResponsiveImageBuilder::getImageStyleUrl()`.
fn image_style_url(ctx: &PageContext, style_name: &str, uri: &str) -> String {
    if style_name == EMPTY_IMAGE {
        return "data:image/gif;base64,R0lGODlhAQABAIABAP///wAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw=="
            .into();
    }
    match style(ctx, style_name) {
        Some(s) => image_url(&s, ctx, uri),
        None => rupal_module_image::file_url(uri),
    }
}

fn image_url(s: &ImageStyle, ctx: &PageContext, uri: &str) -> String {
    s.build_url(uri, &ctx.config.private_key, &ctx.config.hash_salt)
}

/// `ResponsiveImageBuilder::buildSourceAttributes()` (keys in PHP's
/// `Attribute` order).
fn source_attributes(
    ctx: &PageContext,
    uri: &str,
    dims: (Option<i64>, Option<i64>),
    media_query: &str,
    multipliers: &[(String, ImageMapping)],
) -> Result<PhpArray, String> {
    let extension = uri
        .rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .map_or("", |(_, e)| e);
    let mut sizes: Vec<String> = Vec::new();
    // ksort() of integer keys; a later source with the same key replaces
    // the earlier one in place.
    let mut srcset: Vec<(i64, String)> = Vec::new();
    let mut set = |key: i64, value: String| match srcset.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = value,
        None => srcset.push((key, value)),
    };
    let mut mimes: Vec<Option<&'static str>> = Vec::new();
    let mut dimensions = (None, None);
    for (multiplier, mapping) in multipliers.iter().rev() {
        match mapping {
            ImageMapping::Sizes(size_list, styles) => {
                for name in styles {
                    dimensions = image_dimensions(ctx, name, dims);
                    mimes.push(mime_type(ctx, name, extension)?);
                    // PHP's LogicException (a 500 page).
                    let Some(width) = dimensions.0 else {
                        return Err(format!(
                            "Could not determine image width for '{uri}' using image style with ID: {name}. This image style can not be used for a responsive image style mapping using the 'sizes' attribute."
                        ));
                    };
                    set(
                        width,
                        format!("{} {width}w", image_style_url(ctx, name, uri)),
                    );
                    let mut merged: Vec<String> = size_list.split(',').map(str::to_owned).collect();
                    merged.append(&mut sizes);
                    sizes = merged;
                }
            }
            ImageMapping::ImageStyle(name) => {
                mimes.push(mime_type(ctx, name, extension)?);
                // intval(mb_substr($multiplier, 0, -1) * 100)
                let factor: f64 = multiplier
                    .get(..multiplier.len().saturating_sub(1))
                    .and_then(|m| m.trim().parse().ok())
                    .unwrap_or(0.0);
                set(
                    (factor * 100.0) as i64,
                    format!("{} {multiplier}", image_style_url(ctx, name, uri)),
                );
                dimensions = image_dimensions(ctx, name, dims);
            }
        }
    }
    srcset.sort_by_key(|(k, _)| *k);
    let mut unique: Vec<String> = Vec::new();
    for (_, s) in srcset {
        if !unique.contains(&s) {
            unique.push(s);
        }
    }
    let mut a = PhpArray::new();
    a.insert("srcset", Value::str(&unique.join(", ")));
    let media_query = media_query.trim();
    if !media_query.is_empty() {
        a.insert("media", Value::str(media_query));
    }
    mimes.dedup();
    let mut distinct = mimes.clone();
    distinct.sort_unstable();
    distinct.dedup();
    // A `NULL` type (an extension outside the map) prints no attribute.
    if distinct.len() == 1
        && let Some(mime) = distinct[0]
    {
        a.insert("type", Value::str(mime));
    }
    if !sizes.is_empty() {
        let mut unique: Vec<String> = Vec::new();
        for s in sizes {
            if !unique.contains(&s) {
                unique.push(s);
            }
        }
        a.insert("sizes", Value::str(&unique.join(",")));
    }
    if let (Some(w), Some(h)) = dimensions
        && w != 0
        && h != 0
    {
        a.insert("width", Value::Int(w));
        a.insert("height", Value::Int(h));
    }
    Ok(a)
}

/// `ResponsiveImageThemeHooks::preprocessResponsiveImageFormatter()`.
pub fn preprocess_responsive_image_formatter(v: &mut PhpArray, ctx: &PageContext) {
    let id = text(v.get("responsive_image_style_id"));
    let mut image = PhpArray::new();
    if ResponsiveImageStyle::load(ctx, &id).is_some() {
        image.insert("#type", Value::str("responsive_image"));
        image.insert("#responsive_image_style_id", Value::str(&id));
    } else {
        image.insert("#theme", Value::str("image"));
    }
    let item = match v.get("item") {
        Some(Value::Array(i)) => i.clone(),
        _ => PhpArray::new(),
    };
    let mut attributes = PhpArray::new();
    if let Some(title) = item.get("title")
        && !matches!(title, Value::Null)
        && !text(Some(title)).is_empty()
    {
        attributes.insert("title", title.clone());
    }
    attributes.insert("alt", item.get("alt").cloned().unwrap_or(Value::Null));
    image.insert("#uri", item.get("uri").cloned().unwrap_or(Value::Null));
    // array_merge($attributes, $variables['attributes'])
    let extra = v
        .get("attributes")
        .and_then(attribute_array_or_array)
        .unwrap_or_default();
    for (k, x) in extra.iter() {
        attributes.insert(k.clone(), x.clone());
    }
    for key in ["width", "height"] {
        image.insert(
            format!("#{key}").as_str(),
            item.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    image.insert("#attributes", Value::Array(attributes));
    // `{{ link(responsive_image, url) }}` (`image_link: content`).
    rupal_module_image::link_image(v, &mut image, Some(ctx));
    v.insert("responsive_image", Value::Array(image));
}

fn attribute_array_or_array(v: &Value) -> Option<PhpArray> {
    match v {
        Value::Array(a) => Some(a.clone()),
        other => attribute_array(other),
    }
}

/// `ResponsiveImageThemeHooks::preprocessResponsiveImage()`.
///
/// # Errors
///
/// A not-implemented message for the cases that are not ported.
pub fn preprocess_responsive_image(v: &mut PhpArray, ctx: &PageContext) -> Result<(), String> {
    let set = |v: &PhpArray, k: &str| v.get(k).is_some_and(|x| !matches!(x, Value::Null));
    if (set(v, "width") && empty_dim(v.get("width")))
        || (set(v, "height") && empty_dim(v.get("height")))
    {
        v.remove("width");
        v.remove("height");
    }
    let id = text(v.get("responsive_image_style_id"));
    let Some(style) = ResponsiveImageStyle::load(ctx, &id) else {
        // PHP also logs "Failed to load responsive image style: ..." to the
        // `responsive_image` channel (not written by Rupal); the template
        // prints an empty `<picture>`.
        v.insert("img_element", Value::Array(PhpArray::new()));
        return Ok(());
    };
    let uri = text(v.get("uri"));
    let dims = (number(v.get("width")), number(v.get("height")));
    // buildSourceAttributes(): without both dimensions the image file is
    // read (once here; PHP reads it for each source).
    let mut source_dims =
        (!(dims.0.is_none_or(|w| w == 0) || dims.1.is_none_or(|h| h == 0))).then_some(dims);
    let mut extensions = ctx.modules.clone();
    extensions.extend(ctx.installed_themes.iter().cloned());
    let breakpoints = breakpoints_by_group(&extensions, &style.breakpoint_group)?;
    let mut sources: Vec<PhpArray> = Vec::new();
    for (breakpoint_id, multipliers) in &style.keyed_mappings {
        if let Some(b) = breakpoints.iter().find(|b| b.id == *breakpoint_id) {
            let read = *source_dims.get_or_insert_with(|| file_dimensions(ctx, &uri));
            sources.push(source_attributes(
                ctx,
                &uri,
                read,
                &b.media_query,
                multipliers,
            )?);
        }
    }
    let mut attributes = v
        .get("attributes")
        .and_then(attribute_array_or_array)
        .unwrap_or_default();
    let output_image_tag = sources.len() == 1 && !sources[0].contains_key("media");
    if output_image_tag {
        for (k, x) in sources[0].iter() {
            if String::from_utf8_lossy(&k.to_php_string()) != "type" {
                attributes.insert(k.clone(), x.clone());
            }
        }
    }
    v.insert("output_image_tag", Value::Bool(output_image_tag));
    if !sources.is_empty() {
        let mut list = PhpArray::new();
        for s in sources {
            list.push(attribute_value(s));
        }
        v.insert("sources", Value::Array(list));
    }
    let mut img = PhpArray::new();
    img.insert("#theme", Value::str("image"));
    img.insert(
        "#uri",
        Value::str(&image_style_url(ctx, &style.fallback_image_style, &uri)),
    );
    img.insert("#attributes", Value::Array(PhpArray::new()));
    let fallback = image_dimensions(ctx, &style.fallback_image_style, dims);
    let int_or_null = |x: Option<i64>| x.map_or(Value::Null, Value::Int);
    img.insert("#width", int_or_null(fallback.0));
    img.insert("#height", int_or_null(fallback.1));
    if let Some(alt) = attributes.remove("alt") {
        img.insert("#alt", alt);
    }
    if let Some(title) = attributes.remove("title") {
        img.insert("#title", title);
    }
    if let Some(w) = fallback.0 {
        attributes.insert("width", Value::Int(w));
    }
    if let Some(h) = fallback.1 {
        attributes.insert("height", Value::Int(h));
    }
    img.insert("#attributes", Value::Array(attributes.clone()));
    v.insert("attributes", Value::Array(attributes));
    v.insert("img_element", Value::Array(img));
    Ok(())
}

/// Registers the preprocess callbacks and the `responsive_image` element.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    let formatter_ctx = Arc::clone(&ctx);
    args.preprocess.register(PREPROCESS_FORMATTER, move |v, _| {
        preprocess_responsive_image_formatter(v, &formatter_ctx);
    });
    args.preprocess.register(PREPROCESS_IMAGE, move |v, pc| {
        if let Err(message) = preprocess_responsive_image(v, &ctx) {
            pc.fail(message);
        }
    });
    let mut info = PhpArray::new();
    info.insert("#theme", Value::str("responsive_image"));
    args.element_info.register("responsive_image", info);
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;
