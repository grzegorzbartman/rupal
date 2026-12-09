//! The image toolkit: what PHP's `GDToolkit` and its operations do, on a
//! GD-like truecolor image.
//!
//! Pixels are GD truecolor values: 8-bit red, green and blue and a 7-bit
//! alpha (0 opaque, 127 transparent), so that the alpha conversions on load
//! and save are GD's. The resampling is `gdImageCopyResampled()` (area
//! average weighted by alpha) and the pixel writes are `gdImageSetPixel()`
//! with GD's alpha blending, so dimensions and pixels follow GD 2.3.3; the
//! encoders are Rust crates (PNG, JPEG, GIF, lossless WebP, AVIF with
//! ravif), so the bytes differ from libpng/libjpeg/libwebp/libavif.

use std::io::Cursor;

/// GD's `gdAlphaMax` (fully transparent).
const ALPHA_MAX: u32 = 127;

/// `system.image.gd:jpeg_quality` default.
pub const DEFAULT_JPEG_QUALITY: u8 = 75;

/// The AVIF quality of ravif that gives the size of libgd's default
/// (`imageavif()` quality -1: quantizer 30 of 63, speed 6).
pub const AVIF_QUALITY: f32 = 60.0;

/// The AVIF encoder speed (libgd's default 6).
pub const AVIF_SPEED: u8 = 6;

/// An error of the toolkit.
#[derive(Debug, thiserror::Error)]
pub enum ToolkitError {
    /// The bytes are not an image of a supported type.
    #[error("unsupported image: {0}")]
    Unsupported(String),
    /// Decoding failed.
    #[error("decode: {0}")]
    Decode(String),
    /// Encoding failed.
    #[error("encode: {0}")]
    Encode(String),
    /// Invalid operation arguments (`InvalidArgumentException`).
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// The image types of the GD toolkit (`IMAGETYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    /// `IMAGETYPE_PNG`.
    Png,
    /// `IMAGETYPE_JPEG`.
    Jpeg,
    /// `IMAGETYPE_GIF`.
    Gif,
    /// `IMAGETYPE_WEBP`.
    Webp,
    /// `IMAGETYPE_AVIF`.
    Avif,
}

impl ImageType {
    /// `extensionToImageType()`: `jpg`, `jpeg`, `jpe` are JPEG.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" | "jpe" => Some(Self::Jpeg),
            "gif" => Some(Self::Gif),
            "webp" => Some(Self::Webp),
            "avif" => Some(Self::Avif),
            _ => None,
        }
    }

    /// `image_type_to_mime_type()`.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
        }
    }

    /// The type of image bytes (`getimagesize()` by signature).
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"GIF8") {
            Some(Self::Gif)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if bytes.get(4..12) == Some(b"ftypavif") || bytes.get(4..12) == Some(b"ftypavis") {
            Some(Self::Avif)
        } else {
            None
        }
    }

    fn is_alpha_format(self) -> bool {
        matches!(self, Self::Png | Self::Webp | Self::Avif)
    }
}

/// A GD truecolor value: `(alpha << 24) | (red << 16) | (green << 8) | blue`.
type Pixel = u32;

fn rgba(r: u32, g: u32, b: u32, a: u32) -> Pixel {
    (a << 24) | (r << 16) | (g << 8) | b
}

fn red(p: Pixel) -> u32 {
    (p >> 16) & 0xff
}

fn green(p: Pixel) -> u32 {
    (p >> 8) & 0xff
}

fn blue(p: Pixel) -> u32 {
    p & 0xff
}

fn alpha(p: Pixel) -> u32 {
    (p >> 24) & 0x7f
}

/// GD's 8-bit to 7-bit alpha on load (`gdAlphaMax - (a >> 1)`).
fn alpha_from_8(a: u8) -> u32 {
    ALPHA_MAX - (u32::from(a) >> 1)
}

/// GD's 7-bit to 8-bit alpha on save (`255 - ((a << 1) + (a >> 6))`).
fn alpha_to_8(a: u32) -> u8 {
    u8::try_from(255 - ((a << 1) + (a >> 6))).unwrap_or(0)
}

/// `gdAlphaBlend()`.
fn alpha_blend(dst: Pixel, src: Pixel) -> Pixel {
    let src_alpha = alpha(src);
    if src_alpha == 0 {
        return src;
    }
    let dst_alpha = alpha(dst);
    if src_alpha == ALPHA_MAX {
        return dst;
    }
    if dst_alpha == ALPHA_MAX {
        return src;
    }
    let src_weight = ALPHA_MAX - src_alpha;
    let dst_weight = (ALPHA_MAX - dst_alpha) * src_alpha / ALPHA_MAX;
    let tot_weight = src_weight + dst_weight;
    let a = src_alpha * dst_alpha / ALPHA_MAX;
    let mix = |s: u32, d: u32| (s * src_weight + d * dst_weight) / tot_weight;
    rgba(
        mix(red(src), red(dst)),
        mix(green(src), green(dst)),
        mix(blue(src), blue(dst)),
        a,
    )
}

/// A GD truecolor image (`imagecreatetruecolor()`), with its alpha blending
/// flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdImage {
    width: u32,
    height: u32,
    pixels: Vec<Pixel>,
    alpha_blending: bool,
}

impl GdImage {
    /// `imagecreatetruecolor()`: opaque black, alpha blending on.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
            alpha_blending: true,
        }
    }

    /// `imagesx()`.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// `imagesy()`.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// `gdImageGetTrueColorPixel()`: 0 (opaque black) outside the image.
    fn get(&self, x: i64, y: i64) -> Pixel {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return 0;
        }
        self.pixels[y as usize * self.width as usize + x as usize]
    }

    /// `gdImageSetPixel()` (blends when alpha blending is on).
    fn set(&mut self, x: i64, y: i64, p: Pixel) {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return;
        }
        let i = y as usize * self.width as usize + x as usize;
        self.pixels[i] = if self.alpha_blending {
            alpha_blend(self.pixels[i], p)
        } else {
            p
        };
    }

    /// `imagefill()` of a new image (the whole image has one color).
    fn fill(&mut self, p: Pixel) {
        self.pixels.fill(p);
    }

    /// The pixels as 8-bit RGBA (GD's alpha conversion on save).
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &p in &self.pixels {
            out.extend_from_slice(&[
                red(p) as u8,
                green(p) as u8,
                blue(p) as u8,
                alpha_to_8(alpha(p)),
            ]);
        }
        out
    }

    /// An image from 8-bit RGBA (GD's alpha conversion on load).
    pub fn from_rgba8(width: u32, height: u32, data: &[u8]) -> Self {
        let mut img = Self::new(width, height);
        for (p, c) in img.pixels.iter_mut().zip(data.chunks_exact(4)) {
            *p = rgba(
                u32::from(c[0]),
                u32::from(c[1]),
                u32::from(c[2]),
                alpha_from_8(c[3]),
            );
        }
        img
    }
}

/// `gdImageCopyResampled()` (libgd 2.3.3).
#[allow(clippy::too_many_arguments)]
fn copy_resampled(
    dst: &mut GdImage,
    src: &GdImage,
    dst_x: i64,
    dst_y: i64,
    src_x: i64,
    src_y: i64,
    dst_w: i64,
    dst_h: i64,
    src_w: i64,
    src_h: i64,
) {
    let max = f64::from(ALPHA_MAX);
    for y in dst_y..dst_y + dst_h {
        for x in dst_x..dst_x + dst_w {
            let (mut spixels, mut r, mut g, mut b, mut a) = (0.0, 0.0, 0.0, 0.0, 0.0);
            let (mut alpha_sum, mut contrib_sum) = (0.0f64, 0.0f64);
            let sy1 = (y - dst_y) as f64 * src_h as f64 / dst_h as f64;
            let sy2 = (y + 1 - dst_y) as f64 * src_h as f64 / dst_h as f64;
            let mut sy = sy1;
            loop {
                let yportion;
                if sy.trunc() == sy1.trunc() {
                    let mut yp = 1.0 - (sy - sy.trunc());
                    if yp > sy2 - sy1 {
                        yp = sy2 - sy1;
                    }
                    yportion = yp;
                    sy = sy.trunc();
                } else if sy == sy2.floor() {
                    yportion = sy2 - sy2.trunc();
                } else {
                    yportion = 1.0;
                }
                let sx1 = (x - dst_x) as f64 * src_w as f64 / dst_w as f64;
                let sx2 = (x + 1 - dst_x) as f64 * src_w as f64 / dst_w as f64;
                let mut sx = sx1;
                loop {
                    let xportion;
                    if sx.floor() == sx1.trunc() {
                        let mut xp = 1.0 - (sx - sx.trunc());
                        if xp > sx2 - sx1 {
                            xp = sx2 - sx1;
                        }
                        xportion = xp;
                        sx = sx.trunc();
                    } else if sx == sx2.floor() {
                        xportion = sx2 - sx2.trunc();
                    } else {
                        xportion = 1.0;
                    }
                    let contribution = xportion * yportion;
                    let p = src.get(sx as i64 + src_x, sy as i64 + src_y);
                    let alpha_factor = (max - f64::from(alpha(p))) * contribution;
                    r += f64::from(red(p)) * alpha_factor;
                    g += f64::from(green(p)) * alpha_factor;
                    b += f64::from(blue(p)) * alpha_factor;
                    a += f64::from(alpha(p)) * contribution;
                    alpha_sum += alpha_factor;
                    contrib_sum += contribution;
                    spixels += xportion * yportion;
                    sx += 1.0;
                    if sx >= sx2 {
                        break;
                    }
                }
                sy += 1.0;
                if sy >= sy2 {
                    break;
                }
            }
            if spixels != 0.0 {
                r /= spixels;
                g /= spixels;
                b /= spixels;
                a /= spixels;
            }
            if alpha_sum != 0.0 {
                if contrib_sum != 0.0 {
                    alpha_sum /= contrib_sum;
                }
                r /= alpha_sum;
                g /= alpha_sum;
                b /= alpha_sum;
            }
            let channel = |v: f64| if v >= 255.5 { 255 } else { (v + 0.5) as u32 };
            let a = if a >= max + 0.5 {
                ALPHA_MAX
            } else {
                (a + 0.5) as u32
            };
            dst.set(
                x + dst_x,
                y + dst_y,
                rgba(channel(r), channel(g), channel(b), a),
            );
        }
    }
}

/// An image loaded by the toolkit: the GD image, its type and the
/// transparent color of a palette image (`getTransparentColor()`).
#[derive(Debug, Clone)]
pub struct ToolkitImage {
    image: GdImage,
    image_type: ImageType,
    transparent_color: Option<(u8, u8, u8)>,
}

impl ToolkitImage {
    /// `GDToolkit::load()`: `imagecreatefrom<type>()`; palette images become
    /// truecolor on a `create_new` canvas (the transparent index keeps the
    /// canvas fill).
    ///
    /// # Errors
    ///
    /// An unknown type or undecodable bytes. AVIF sources are not decoded
    /// (no AV1 decoder).
    pub fn load(bytes: &[u8]) -> Result<Self, ToolkitError> {
        let image_type = ImageType::sniff(bytes)
            .ok_or_else(|| ToolkitError::Unsupported("unknown signature".into()))?;
        let format = match image_type {
            ImageType::Png => image::ImageFormat::Png,
            ImageType::Jpeg => image::ImageFormat::Jpeg,
            ImageType::Gif => image::ImageFormat::Gif,
            ImageType::Webp => image::ImageFormat::WebP,
            ImageType::Avif => {
                return Err(ToolkitError::Unsupported("AVIF source images".into()));
            }
        };
        let decoded = image::load_from_memory_with_format(bytes, format)
            .map_err(|e| ToolkitError::Decode(e.to_string()))?;
        let buffer = decoded.to_rgba8();
        let (w, h) = buffer.dimensions();
        let mut transparent_color = None;
        let mut image = GdImage::from_rgba8(w, h, buffer.as_raw());
        if image_type == ImageType::Gif {
            // A GIF is a palette image: its transparent index keeps the
            // create_new fill (white, or the transparent color) with alpha 127.
            let fill = rgba(255, 255, 255, ALPHA_MAX);
            for p in &mut image.pixels {
                if alpha(*p) == ALPHA_MAX {
                    transparent_color.get_or_insert((
                        red(*p) as u8,
                        green(*p) as u8,
                        blue(*p) as u8,
                    ));
                    *p = fill;
                } else {
                    *p = rgba(red(*p), green(*p), blue(*p), 0);
                }
            }
        }
        Ok(Self {
            image,
            image_type,
            transparent_color,
        })
    }

    /// The current image.
    pub fn image(&self) -> &GdImage {
        &self.image
    }

    /// `getType()`.
    pub fn image_type(&self) -> ImageType {
        self.image_type
    }

    /// `getWidth()`.
    pub fn width(&self) -> u32 {
        self.image.width
    }

    /// `getHeight()`.
    pub fn height(&self) -> u32 {
        self.image.height
    }

    /// The `create_new` operation (`CreateNew`).
    fn create_new(&self, width: i64, height: i64, image_type: ImageType) -> GdImage {
        let mut img = GdImage::new(
            u32::try_from(width).unwrap_or(0),
            u32::try_from(height).unwrap_or(0),
        );
        match image_type {
            ImageType::Png | ImageType::Webp | ImageType::Avif => {
                img.fill(rgba(0, 0, 0, ALPHA_MAX));
            }
            ImageType::Gif => {
                let (r, g, b) = self.transparent_color.unwrap_or((255, 255, 255));
                img.fill(rgba(u32::from(r), u32::from(g), u32::from(b), ALPHA_MAX));
            }
            ImageType::Jpeg => img.fill(rgba(255, 255, 255, 0)),
        }
        img
    }

    fn resample_into(&mut self, args: ResampleArgs, image_type: ImageType) {
        let mut dst = self.create_new(args.width, args.height, image_type);
        copy_resampled(
            &mut dst,
            &self.image,
            0,
            0,
            args.x,
            args.y,
            args.width,
            args.height,
            args.src_w,
            args.src_h,
        );
        self.image = dst;
        self.image_type = image_type;
    }

    fn w(&self) -> i64 {
        i64::from(self.image.width)
    }

    fn h(&self) -> i64 {
        i64::from(self.image.height)
    }

    /// The `resize` operation.
    ///
    /// # Errors
    ///
    /// Width or height not positive.
    pub fn resize(&mut self, width: f64, height: f64) -> Result<(), ToolkitError> {
        let (width, height) = (width.round() as i64, height.round() as i64);
        if width <= 0 || height <= 0 {
            return Err(ToolkitError::InvalidArgument(format!(
                "resize {width}x{height}"
            )));
        }
        let (src_w, src_h) = (self.w(), self.h());
        self.resample_into(
            ResampleArgs {
                x: 0,
                y: 0,
                width,
                height,
                src_w,
                src_h,
            },
            self.image_type,
        );
        Ok(())
    }

    /// The `scale` operation (`Scale::validateArguments()`, `execute()`).
    ///
    /// # Errors
    ///
    /// No dimension, or a computed dimension that is not positive.
    pub fn scale(
        &mut self,
        width: Option<f64>,
        height: Option<f64>,
        upscale: bool,
    ) -> Result<(), ToolkitError> {
        let (mut w, mut h) = (width.unwrap_or(0.0), height.unwrap_or(0.0));
        if w == 0.0 && h == 0.0 {
            return Err(ToolkitError::InvalidArgument(
                "scale without dimensions".into(),
            ));
        }
        let aspect = self.h() as f64 / self.w() as f64;
        if (w != 0.0 && h == 0.0) || (w != 0.0 && h != 0.0 && aspect < h / w) {
            h = (w * aspect).round();
        } else {
            w = (h / aspect).round();
        }
        let (w, h) = (w.round() as i64, h.round() as i64);
        if w <= 0 || h <= 0 {
            return Err(ToolkitError::InvalidArgument(format!("scale {w}x{h}")));
        }
        if (w != self.w() || h != self.h()) && (upscale || (w <= self.w() && h <= self.h())) {
            return self.resize(w as f64, h as f64);
        }
        Ok(())
    }

    /// The `crop` operation.
    ///
    /// # Errors
    ///
    /// No dimension, or a dimension that is not positive.
    pub fn crop(
        &mut self,
        x: f64,
        y: f64,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Result<(), ToolkitError> {
        let (w0, h0) = (width.unwrap_or(0.0), height.unwrap_or(0.0));
        if w0 == 0.0 && h0 == 0.0 {
            return Err(ToolkitError::InvalidArgument(
                "crop without dimensions".into(),
            ));
        }
        let aspect = self.h() as f64 / self.w() as f64;
        let h1 = if h0 == 0.0 { w0 * aspect } else { h0 };
        let w1 = if w0 == 0.0 { h1 / aspect } else { w0 };
        let (x, y, width, height) = (
            x.round() as i64,
            y.round() as i64,
            w1.round() as i64,
            h1.round() as i64,
        );
        if width <= 0 || height <= 0 {
            return Err(ToolkitError::InvalidArgument(format!(
                "crop {width}x{height}"
            )));
        }
        self.resample_into(
            ResampleArgs {
                x,
                y,
                width,
                height,
                src_w: width,
                src_h: height,
            },
            self.image_type,
        );
        Ok(())
    }

    /// The `scale_and_crop` operation with the effect's offsets.
    ///
    /// # Errors
    ///
    /// Width or height not positive.
    pub fn scale_and_crop(
        &mut self,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    ) -> Result<(), ToolkitError> {
        if width <= 0 || height <= 0 {
            return Err(ToolkitError::InvalidArgument(format!(
                "scale_and_crop {width}x{height}"
            )));
        }
        let factor = (width as f64 / self.w() as f64).max(height as f64 / self.h() as f64);
        let rw = (self.w() as f64 * factor).round();
        let rh = (self.h() as f64 * factor).round();
        self.resize(rw, rh)?;
        self.crop(x as f64, y as f64, Some(width as f64), Some(height as f64))
    }

    /// The `convert` operation.
    ///
    /// # Errors
    ///
    /// An extension that the toolkit cannot write.
    pub fn convert(&mut self, extension: &str) -> Result<(), ToolkitError> {
        let image_type = ImageType::from_extension(extension)
            .ok_or_else(|| ToolkitError::InvalidArgument(format!("convert to {extension}")))?;
        let (w, h) = (self.w(), self.h());
        self.resample_into(
            ResampleArgs {
                x: 0,
                y: 0,
                width: w,
                height: h,
                src_w: w,
                src_h: h,
            },
            image_type,
        );
        Ok(())
    }

    /// The `desaturate` operation (`imagefilter(IMG_FILTER_GRAYSCALE)`).
    pub fn desaturate(&mut self) {
        for p in &mut self.image.pixels {
            let v = (0.299 * f64::from(red(*p))
                + 0.587 * f64::from(green(*p))
                + 0.114 * f64::from(blue(*p))) as u32;
            *p = rgba(v, v, v, alpha(*p));
        }
    }

    /// The `rotate` operation for multiples of 90 degrees (`imagerotate()`
    /// takes its exact path for them).
    ///
    /// # Errors
    ///
    /// Other angles (GD's interpolated rotation is not ported).
    pub fn rotate(&mut self, degrees: f64) -> Result<(), ToolkitError> {
        let d = degrees - (degrees / 360.0).floor() * 360.0;
        let quarter = d / 90.0;
        if quarter.fract() != 0.0 {
            return Err(ToolkitError::Unsupported(format!(
                "rotate by {degrees} degrees"
            )));
        }
        for _ in 0..(quarter as u32) {
            // One quarter clockwise.
            let (w, h) = (self.image.width, self.image.height);
            let mut out = GdImage::new(h, w);
            out.alpha_blending = self.image.alpha_blending;
            for y in 0..h {
                for x in 0..w {
                    out.pixels[(x * h + (h - 1 - y)) as usize] =
                        self.image.pixels[(y * w + x) as usize];
                }
            }
            self.image = out;
        }
        Ok(())
    }

    /// `GDToolkit::save()`: the bytes of the image in its type.
    ///
    /// # Errors
    ///
    /// Encoder errors, or a type that cannot be written.
    pub fn save(&self, jpeg_quality: u8) -> Result<Vec<u8>, ToolkitError> {
        let (w, h) = (self.image.width, self.image.height);
        let enc = |e: image::ImageError| ToolkitError::Encode(e.to_string());
        let mut out = Cursor::new(Vec::new());
        match self.image_type {
            ImageType::Png => {
                // libgd: zlib level -1 (6), libpng's adaptive filters.
                image::codecs::png::PngEncoder::new_with_quality(
                    &mut out,
                    image::codecs::png::CompressionType::Level(6),
                    image::codecs::png::FilterType::Adaptive,
                )
                .write_image(
                    &self.image.to_rgba8(),
                    w,
                    h,
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(enc)?;
            }
            ImageType::Jpeg => {
                let rgb: Vec<u8> = self
                    .image
                    .pixels
                    .iter()
                    .flat_map(|&p| [red(p) as u8, green(p) as u8, blue(p) as u8])
                    .collect();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, jpeg_quality)
                    .write_image(&rgb, w, h, image::ExtendedColorType::Rgb8)
                    .map_err(enc)?;
            }
            ImageType::Gif => {
                // GIF has one transparent index: only fully transparent
                // pixels stay transparent (GD's palette conversion of
                // partially transparent pixels is not emulated).
                let mut px = self.image.to_rgba8();
                for c in px.chunks_exact_mut(4) {
                    c[3] = if c[3] == 0 { 0 } else { 255 };
                }
                let buf = image::RgbaImage::from_raw(w, h, px)
                    .ok_or_else(|| ToolkitError::Encode("gif buffer".into()))?;
                let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
                encoder.encode_frame(image::Frame::new(buf)).map_err(enc)?;
            }
            ImageType::Webp => {
                image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                    .write_image(
                        &self.image.to_rgba8(),
                        w,
                        h,
                        image::ExtendedColorType::Rgba8,
                    )
                    .map_err(enc)?;
            }
            ImageType::Avif => return encode_avif(&self.image),
        }
        Ok(out.into_inner())
    }

    /// True if the toolkit writes alpha for the current type.
    pub fn saves_alpha(&self) -> bool {
        self.image_type.is_alpha_format()
    }
}

use image::ImageEncoder;

#[derive(Debug, Clone, Copy)]
struct ResampleArgs {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    src_w: i64,
    src_h: i64,
}

/// `imageavif()` with libgd's defaults, through ravif.
fn encode_avif(img: &GdImage) -> Result<Vec<u8>, ToolkitError> {
    let pixels: Vec<ravif::RGBA8> = img
        .to_rgba8()
        .chunks_exact(4)
        .map(|c| ravif::RGBA8::new(c[0], c[1], c[2], c[3]))
        .collect();
    let encoded = ravif::Encoder::new()
        .with_quality(AVIF_QUALITY)
        .with_alpha_quality(AVIF_QUALITY)
        .with_speed(AVIF_SPEED)
        .with_num_threads(Some(1))
        .encode_rgba(ravif::Img::new(
            pixels.as_slice(),
            img.width as usize,
            img.height as usize,
        ))
        .map_err(|e| ToolkitError::Encode(e.to_string()))?;
    Ok(encoded.avif_file)
}

/// The width and height in an AVIF file (the `ispe` property).
pub fn avif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let i = bytes.windows(4).position(|w| w == b"ispe")?;
    let be = |o: usize| -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(o..o + 4)?.try_into().ok()?))
    };
    Some((be(i + 8)?, be(i + 12)?))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn alpha_round_trip_like_gd() {
        assert_eq!(alpha_from_8(255), 0);
        assert_eq!(alpha_from_8(0), 127);
        assert_eq!(alpha_to_8(0), 255);
        assert_eq!(alpha_to_8(127), 0);
        assert_eq!(alpha_to_8(alpha_from_8(128)), 129);
    }

    #[test]
    fn identity_copy_keeps_pixels() {
        let mut src = GdImage::new(3, 2);
        for (i, p) in src.pixels.iter_mut().enumerate() {
            *p = rgba(i as u32 * 40, 10, 200, if i == 2 { 127 } else { 0 });
        }
        let mut dst = GdImage::new(3, 2);
        dst.fill(rgba(0, 0, 0, 127));
        copy_resampled(&mut dst, &src, 0, 0, 0, 0, 3, 2, 3, 2);
        assert_eq!(dst.pixels[0], src.pixels[0]);
        assert_eq!(dst.pixels[5], src.pixels[5]);
        // A fully transparent pixel has no color weight: black transparent.
        assert_eq!(dst.pixels[2], rgba(0, 0, 0, 127));
    }

    #[test]
    fn rotate_quarter_clockwise() {
        let mut t = ToolkitImage {
            image: GdImage::from_rgba8(2, 1, &[1, 0, 0, 255, 2, 0, 0, 255]),
            image_type: ImageType::Png,
            transparent_color: None,
        };
        t.rotate(90.0).unwrap();
        assert_eq!((t.width(), t.height()), (1, 2));
        assert_eq!(red(t.image.pixels[0]), 1);
        assert_eq!(red(t.image.pixels[1]), 2);
    }
}
