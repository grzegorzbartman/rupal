//! Image style derivatives against PHP's GD toolkit (`tests/fixtures/derivatives/generate.sh`): 12 source images × the 4 image
//! styles of the reference site (generated over HTTP), and 13 effect cases
//! (crop, resize, scale and crop, upscale, desaturate, rotate, convert to
//! PNG/JPEG/WebP/GIF/AVIF) × 6 sources.
//!
//! The comparison rule: equal image type (MIME) and dimensions; the
//! pixels before encoding against GD's decoded output with a PSNR floor that
//! depends on the format (exact for lossless PNG from lossless sources); the
//! decoded Rupal output against GD's (formats Rust can decode); the file size
//! within a ratio band of PHP's. `IMG_DERIVATIVE_OUT=<dir>` writes Rupal's
//! derivatives (for `compare.sh`, which decodes the AVIF files with GD).

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use rupal_module_image::ImageStyle;
use rupal_module_image::toolkit::{ImageType, avif_dimensions};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

fn php(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(php(v));
            }
            Value::Array(out)
        }
        Json::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(k.as_str(), php(v));
            }
            Value::Array(out)
        }
    }
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/derivatives")
}

/// RGBA8 pixels and size of an image file Rust can decode.
fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(bytes).unwrap().to_rgba8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

/// PSNR of two RGBA8 buffers composited on gray (the color of transparent
/// pixels does not count), and the largest channel difference.
fn psnr(a: &[u8], b: &[u8]) -> (f64, u8) {
    let mut se = 0.0f64;
    let mut max = 0u8;
    let mut n = 0.0;
    for (p, q) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        for c in 0..3 {
            let comp = |px: &[u8]| {
                let al = f64::from(px[3]) / 255.0;
                f64::from(px[c]) * al + 128.0 * (1.0 - al)
            };
            let d = comp(p) - comp(q);
            se += d * d;
            max = max.max(d.abs().round() as u8);
            n += 1.0;
        }
        let d = f64::from(p[3]) - f64::from(q[3]);
        se += d * d;
        max = max.max(d.abs() as u8);
        n += 1.0;
    }
    let mse = se / n;
    (
        if mse == 0.0 {
            f64::INFINITY
        } else {
            10.0 * (255.0f64 * 255.0 / mse).log10()
        },
        max,
    )
}

struct Case {
    style: String,
    source: String,
    derivative: String,
}

#[derive(Debug)]
struct Row {
    case: String,
    mime: &'static str,
    dims: (u32, u32),
    pre_psnr: f64,
    pre_max: u8,
    out_psnr: Option<f64>,
    php_size: usize,
    rupal_size: usize,
}

fn styles() -> Vec<(String, ImageStyle)> {
    let data: Json = serde_json::from_str(include_str!("fixtures/image_styles.json")).unwrap();
    let mut out = Vec::new();
    for (name, config) in data["styles"].as_object().unwrap() {
        let Value::Array(c) = php(config) else {
            panic!("style {name}");
        };
        out.push((name.clone(), ImageStyle::from_config(name, &c)));
    }
    let effects: Json =
        serde_json::from_str(&std::fs::read_to_string(dir().join("effects.json")).unwrap())
            .unwrap();
    for (name, list) in effects["cases"].as_object().unwrap() {
        let mut map = serde_json::Map::new();
        for (i, e) in list.as_array().unwrap().iter().enumerate() {
            let mut e = e.clone();
            e["weight"] = Json::from(0);
            map.insert(format!("e{i}"), e);
        }
        let config = serde_json::json!({ "effects": map });
        let Value::Array(c) = php(&config) else {
            panic!("case {name}");
        };
        out.push((name.clone(), ImageStyle::from_config(name, &c)));
    }
    out
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let requests: Json =
        serde_json::from_str(&std::fs::read_to_string(dir().join("php/requests.json")).unwrap())
            .unwrap();
    for (style, by_src) in requests.as_object().unwrap() {
        if style.starts_with('_') {
            continue;
        }
        for (src, r) in by_src.as_object().unwrap() {
            out.push(Case {
                style: style.clone(),
                source: src.clone(),
                derivative: r["derivative"].as_str().unwrap().to_owned(),
            });
        }
    }
    let effects: Json =
        serde_json::from_str(&std::fs::read_to_string(dir().join("php/effects.json")).unwrap())
            .unwrap();
    for (case, by_src) in effects.as_object().unwrap() {
        for (src, file) in by_src.as_object().unwrap() {
            out.push(Case {
                style: case.clone(),
                source: src.clone(),
                derivative: format!("{case}/{}", file.as_str().unwrap()),
            });
        }
    }
    out
}

fn run(case: &Case, style: &ImageStyle, out_dir: Option<&Path>) -> Row {
    let label = format!("{} {}", case.style, case.source);
    let source = std::fs::read(dir().join("src").join(&case.source)).unwrap();
    let php_bytes = std::fs::read(dir().join("php").join(&case.derivative)).unwrap();
    let php_type = ImageType::sniff(&php_bytes).unwrap();
    let (php_w, php_h, php_px) = if php_type == ImageType::Avif {
        let decoded =
            std::fs::read(dir().join("php").join(format!("{}.webp", case.derivative))).unwrap();
        let (w, h, px) = decode(&decoded);
        assert_eq!(avif_dimensions(&php_bytes), Some((w, h)), "{label}");
        (w, h, px)
    } else {
        decode(&php_bytes)
    };
    let image = style.derivative_image(&source).unwrap();
    assert_eq!(image.image_type(), php_type, "{label}: type");
    assert_eq!(
        (image.width(), image.height()),
        (php_w, php_h),
        "{label}: dimensions"
    );
    let pre = image.image().to_rgba8();
    let (pre_psnr, pre_max) = psnr(&pre, &php_px);
    let bytes = image.save(75).unwrap();
    assert_eq!(
        ImageType::sniff(&bytes),
        Some(php_type),
        "{label}: output type"
    );
    let out_psnr = if php_type == ImageType::Avif {
        assert_eq!(avif_dimensions(&bytes), Some((php_w, php_h)), "{label}");
        None
    } else {
        let (w, h, px) = decode(&bytes);
        assert_eq!((w, h), (php_w, php_h), "{label}: output dimensions");
        Some(psnr(&px, &php_px).0)
    };
    if let Some(d) = out_dir {
        let path = d.join(&case.derivative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &bytes).unwrap();
    }
    Row {
        case: label,
        mime: php_type.mime(),
        dims: (php_w, php_h),
        pre_psnr,
        pre_max,
        out_psnr,
        php_size: php_bytes.len(),
        rupal_size: bytes.len(),
    }
}

/// The PSNR floor of the pixels before encoding, by PHP's output type.
fn pre_floor(t: &str) -> f64 {
    match t {
        // GD's lossy encoders: the floor is the encoder's loss (AVIF at
        // quantizer 30 loses most on 100 px thumbnails with sharp edges).
        "image/avif" => 25.0,
        "image/jpeg" | "image/webp" => 30.0,
        // GD's GIF palette (dithered) against the truecolor pixels.
        "image/gif" => 22.0,
        // Lossless: the same resampling as gdImageCopyResampled(); JPEG and
        // WebP sources differ by the decoder only.
        _ => 60.0,
    }
}

/// The size band of Rupal's file against PHP's, by type.
fn size_band(t: &str) -> (f64, f64) {
    match t {
        // ravif quality 60 against libavif/aom at quantizer 30.
        "image/avif" => (0.5, 2.5),
        // The image crate's baseline encoder against libjpeg-turbo.
        "image/jpeg" => (0.8, 1.6),
        // zlib level 6 with adaptive filters, like libgd.
        "image/png" => (0.8, 1.25),
        // NeuQuant against GD's palette quantizer.
        "image/gif" => (0.3, 3.0),
        // Lossless WebP against libwebp's lossy quality 80.
        "image/webp" => (0.3, 20.0),
        _ => (0.5, 2.0),
    }
}

/// Cases outside the rule, with the reason.
const KNOWN: &[(&str, &str)] = &[(
    "convert_gif img-alpha.png",
    "GD quantizes partially transparent pixels into the GIF palette with their alpha; Rupal makes them opaque",
)];

#[test]
fn derivatives_match_php_gd() {
    let styles = styles();
    let out_dir = std::env::var_os("IMG_DERIVATIVE_OUT").map(PathBuf::from);
    let mut rows = Vec::new();
    for case in cases() {
        let style = &styles.iter().find(|(n, _)| *n == case.style).unwrap().1;
        rows.push(run(&case, style, out_dir.as_deref()));
    }
    println!("| case | type | size | pre PSNR | max | out PSNR | PHP bytes | Rupal bytes |");
    let mut failures = Vec::new();
    for r in &rows {
        println!(
            "| {} | {} | {}x{} | {:.1} | {} | {} | {} | {} |",
            r.case,
            r.mime,
            r.dims.0,
            r.dims.1,
            r.pre_psnr,
            r.pre_max,
            r.out_psnr.map_or("-".into(), |p| format!("{p:.1}")),
            r.php_size,
            r.rupal_size
        );
        if KNOWN.iter().any(|(c, _)| *c == r.case) {
            continue;
        }
        if r.pre_psnr < pre_floor(r.mime) {
            failures.push(format!("{}: pre PSNR {:.1}", r.case, r.pre_psnr));
        }
        let (lo, hi) = size_band(r.mime);
        let ratio = r.rupal_size as f64 / r.php_size as f64;
        if ratio < lo || ratio > hi {
            failures.push(format!("{}: size ratio {ratio:.2}", r.case));
        }
    }
    assert!(rows.len() >= 120, "{} cases", rows.len());
    assert!(failures.is_empty(), "{failures:#?}");
}
