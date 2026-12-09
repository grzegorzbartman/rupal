//! The filters that rewrite `<img>` attributes on a DOM: `EditorFileReference` (`editor_file_reference`, the
//! editor module's), `FilterHtmlImageSecure` (`filter_html_image_secure`)
//! and `FilterImageLazyLoad` (`filter_image_lazy_load`). They need site
//! facts that the pure filters do not: the files the text references (by
//! UUID, preloaded by the caller), the site root (`getimagesize()` of a
//! local image) and the request's host (`transformRelative()`).

use std::path::PathBuf;

use rupal_component::html as html_dom;
use rupal_php_compat::{PhpArray, Value};

/// rupal_base's icon of a removed image (`filterSecureImageAlter()`).
pub const ERROR_ICON: &str = "images/image-removed.svg";

/// A file that the text references by `data-entity-uuid` (the facts of
/// `EditorFileReference::process()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorFile {
    /// `id()` (the cache tag `file:<fid>`).
    pub fid: i64,
    /// `createFileUrl()`: the root-relative URL.
    pub url: String,
    /// The image's width and height (`ImageFactory::get($uri)`), `None` for a
    /// file that is not an image.
    pub dimensions: Option<(u32, u32)>,
}

/// What the image filters read from the site.
#[derive(Debug, Clone, Default)]
pub struct FilterEnv {
    /// `base_path()` (`/`).
    pub base_path: String,
    /// The Drupal root (the site root): `filter_html_image_secure` checks
    /// local images there. `None`: unknown (an image fails as not
    /// implemented).
    pub site_root: Option<PathBuf>,
    /// The scheme and host of the request (`http://example.com:8080`):
    /// `transformRelative()` makes such URLs root-relative.
    pub scheme_and_host: Option<String>,
    /// The public files: (root-relative URL prefix, directory). PHP finds
    /// a local image below the Drupal root; Rupal's public files may live
    /// outside the site root (`file_public_base_url`), so a URL below this
    /// prefix is looked up in the directory.
    pub public_files: Option<(String, PathBuf)>,
    /// The URL of the icon that replaces a removed image (`None`: Rupal's
    /// icon below `/rupal/themes/rupal_base/`, without a version).
    pub error_icon: Option<String>,
    /// The files that the text references by UUID: `Some(None)` for a UUID
    /// without a file. `None`: not preloaded (a reference fails as not
    /// implemented).
    pub files: Option<Vec<(String, Option<EditorFile>)>>,
}

impl FilterEnv {
    /// The preloaded file of `uuid`: `None` when the files are unknown.
    fn file(&self, uuid: &str) -> Option<Option<&EditorFile>> {
        let files = self.files.as_ref()?;
        Some(
            files
                .iter()
                .find(|(u, _)| u == uuid)
                .and_then(|(_, f)| f.as_ref()),
        )
    }

    /// The files as the `#rupal_editor_files` property of a
    /// `processed_text` element (uuid => `[fid, url, width, height]` or
    /// `FALSE`).
    #[must_use]
    pub fn files_value(files: &[(String, Option<EditorFile>)]) -> Value {
        let mut out = PhpArray::new();
        for (uuid, f) in files {
            let v = match f {
                None => Value::Bool(false),
                Some(f) => {
                    let mut a = PhpArray::new();
                    a.insert("fid", Value::Int(f.fid));
                    a.insert("url", Value::str(&f.url));
                    if let Some((w, h)) = f.dimensions {
                        a.insert("width", Value::Int(i64::from(w)));
                        a.insert("height", Value::Int(i64::from(h)));
                    }
                    Value::Array(a)
                }
            };
            out.insert(uuid.as_str(), v);
        }
        Value::Array(out)
    }

    /// The files of a `#rupal_editor_files` property.
    #[must_use]
    pub fn files_from_value(v: &Value) -> Option<Vec<(String, Option<EditorFile>)>> {
        let Value::Array(a) = v else { return None };
        let int = |v: Option<&Value>| {
            v.and_then(rupal_typed_data::php::to_string)?
                .parse::<i64>()
                .ok()
        };
        Some(
            a.iter()
                .map(|(k, v)| {
                    let uuid = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                    let file = match v {
                        Value::Array(f) => Some(EditorFile {
                            fid: int(f.get("fid")).unwrap_or(0),
                            url: f
                                .get("url")
                                .and_then(rupal_typed_data::php::to_string)
                                .unwrap_or_default(),
                            dimensions: match (int(f.get("width")), int(f.get("height"))) {
                                (Some(w), Some(h)) => Some((
                                    u32::try_from(w).unwrap_or(0),
                                    u32::try_from(h).unwrap_or(0),
                                )),
                                _ => None,
                            },
                        }),
                        _ => None,
                    };
                    (uuid, file)
                })
                .collect(),
        )
    }
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// `DOMElement::setAttribute()`.
fn set_attr(attrs: &mut Vec<(String, String)>, name: &str, value: &str) {
    match attrs.iter_mut().find(|(n, _)| n == name) {
        Some((_, v)) => *v = value.to_owned(),
        None => attrs.push((name.to_owned(), value.to_owned())),
    }
}

/// The UUIDs of the elements with `data-entity-type="file"` and a
/// `data-entity-uuid` (`_editor_parse_file_uuids()`), in document order,
/// duplicates kept.
#[must_use]
pub fn file_uuids(text: &str) -> Vec<String> {
    let document = html_dom::load(text);
    html_dom::elements(&document)
        .into_iter()
        .filter(|(_, attrs)| attr(attrs, "data-entity-type") == Some("file"))
        .filter_map(|(_, attrs)| attr(attrs.as_slice(), "data-entity-uuid").map(str::to_owned))
        .collect()
}

/// `EditorFileReference::process()`: the current URL and the missing
/// dimensions of each referenced file; the cache tags of the files.
/// `None`: the referenced files are not preloaded.
#[must_use]
pub fn editor_file_reference(text: &str, env: &FilterEnv) -> Option<(String, Vec<String>)> {
    if !text.to_lowercase().contains("data-entity-type=\"file\"") {
        return Some((text.to_owned(), Vec::new()));
    }
    let document = html_dom::load(text);
    let mut tags: Vec<String> = Vec::new();
    for uuid in html_dom::elements(&document)
        .into_iter()
        .filter(|(_, attrs)| attr(attrs, "data-entity-type") == Some("file"))
        .filter_map(|(_, attrs)| attr(attrs.as_slice(), "data-entity-uuid").map(str::to_owned))
    {
        if let Some(f) = env.file(&uuid)? {
            let tag = format!("file:{}", f.fid);
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    let out = html_dom::serialize_rewriting(&document, &|name, attrs| {
        if attr(attrs, "data-entity-type") != Some("file") || attr(attrs, "src").is_none() {
            return;
        }
        let Some(uuid) = attr(attrs, "data-entity-uuid").map(str::to_owned) else {
            return;
        };
        let Some(Some(file)) = env.file(&uuid) else {
            return;
        };
        set_attr(attrs, "src", &file.url);
        if name == "img"
            && let Some((w, h)) = file.dimensions
        {
            if attr(attrs, "width").is_none() {
                set_attr(attrs, "width", &w.to_string());
            }
            if attr(attrs, "height").is_none() {
                set_attr(attrs, "height", &h.to_string());
            }
        }
    });
    Some((out, tags))
}

/// `FileUrlGenerator::transformRelative()`: a URL of this host without
/// its scheme and host.
fn transform_relative(src: &str, scheme_and_host: Option<&str>) -> String {
    let Some(host) = scheme_and_host else {
        return src.to_owned();
    };
    for scheme in ["http://", "https://"] {
        let Some(rest) = src.strip_prefix(scheme) else {
            continue;
        };
        let bare = host.split_once("://").map_or(host, |(_, h)| h);
        if let Some(path) = rest.strip_prefix(bare)
            && (path.is_empty() || path.starts_with('/'))
        {
            return path.to_owned();
        }
    }
    src.to_owned()
}

/// PHP `rawurldecode()`.
fn rawurldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (
                b.get(i + 1).and_then(|c| char::from(*c).to_digit(16)),
                b.get(i + 2).and_then(|c| char::from(*c).to_digit(16)),
            )
        {
            out.push(u8::try_from(h * 16 + l).unwrap_or(0));
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `FilterHtmlImageSecure::process()` with `FilterHooks::
/// filterSecureImageAlter()`: an `<img>` whose `src` is not a local image
/// below the site root becomes the error icon. `None`: the site root is
/// unknown.
#[must_use]
pub fn html_image_secure(
    text: &str,
    env: &FilterEnv,
    is_image: &dyn Fn(&[u8]) -> bool,
) -> Option<String> {
    let root = env.site_root.as_ref()?;
    let document = html_dom::load(text);
    let base = if env.base_path.is_empty() {
        "/"
    } else {
        env.base_path.as_str()
    };
    let out = html_dom::serialize_rewriting(&document, &|name, attrs| {
        if name != "img" {
            return;
        }
        let src = transform_relative(
            attr(attrs, "src").unwrap_or_default(),
            env.scheme_and_host.as_deref(),
        );
        set_attr(attrs, "src", &src);
        let public = env.public_files.as_ref().and_then(|(prefix, dir)| {
            src.strip_prefix(prefix.as_str())
                .map(|rest| dir.join(rawurldecode(rest)))
        });
        let local = public.or_else(|| {
            src.strip_prefix(base)
                .map(|rest| root.join(rawurldecode(rest)))
        });
        if let Some(path) = local
            && std::fs::read(&path).is_ok_and(|b| is_image(&b))
        {
            return;
        }
        // PHP's icon is a Drupal file (`core/misc/icons/e32700/error.svg`):
        // Rupal's own icon of rupal_base.
        let icon = env
            .error_icon
            .clone()
            .unwrap_or_else(|| format!("{base}rupal/themes/rupal_base/{ERROR_ICON}"));
        set_attr(attrs, "src", &icon);
        set_attr(
            attrs,
            "alt",
            &rupal_form::php::to_str(&rupal_form::php::t("Image removed.", &[])),
        );
        set_attr(
            attrs,
            "title",
            &rupal_form::php::to_str(&rupal_form::php::t(
                "This image has been removed. For security reasons, only images from the local domain are allowed.",
                &[],
            )),
        );
        set_attr(attrs, "height", "16");
        set_attr(attrs, "width", "16");
        let class = attr(attrs, "class").map(str::trim).unwrap_or_default();
        let class = if class.is_empty() {
            "filter-image-invalid".to_owned()
        } else {
            format!("{class} filter-image-invalid")
        };
        set_attr(attrs, "class", &class);
    });
    Some(out)
}

/// `FilterImageLazyLoad::process()`: `loading="lazy"` on images with a
/// width and a height that are not `loading="eager"`.
#[must_use]
pub fn image_lazy_load(text: &str) -> String {
    let lower = text.to_lowercase();
    if !lower.contains("<img ") && !lower.contains("data-entity-type=\"file\"") {
        return text.to_owned();
    }
    let document = html_dom::load(text);
    html_dom::serialize_rewriting(&document, &|name, attrs| {
        if name == "img"
            && attr(attrs, "loading") != Some("eager")
            && attr(attrs, "width").is_some()
            && attr(attrs, "height").is_some()
        {
            set_attr(attrs, "loading", "lazy");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_load_needs_dimensions() {
        assert_eq!(
            image_lazy_load(
                "<p><img src=\"/a.png\" width=\"2\" height=\"3\"><img src=\"/b.png\"></p>"
            ),
            "<p><img src=\"/a.png\" width=\"2\" height=\"3\" loading=\"lazy\"><img src=\"/b.png\"></p>"
        );
        assert_eq!(
            image_lazy_load("<img src=\"/a.png\" loading=\"eager\" width=\"2\" height=\"3\">"),
            "<img src=\"/a.png\" loading=\"eager\" width=\"2\" height=\"3\">"
        );
    }

    #[test]
    fn file_reference_sets_url_and_dimensions() {
        let text =
            "<img src=\"/old.png\" data-entity-uuid=\"u1\" data-entity-type=\"file\" alt=\"x\">";
        let env = FilterEnv {
            files: Some(vec![(
                "u1".into(),
                Some(EditorFile {
                    fid: 7,
                    url: "/sites/default/files/inline-images/a.png".into(),
                    dimensions: Some((40, 20)),
                }),
            )]),
            ..FilterEnv::default()
        };
        let (out, tags) = editor_file_reference(text, &env).unwrap_or_default();
        assert_eq!(
            out,
            "<img src=\"/sites/default/files/inline-images/a.png\" data-entity-uuid=\"u1\" data-entity-type=\"file\" alt=\"x\" width=\"40\" height=\"20\">"
        );
        assert_eq!(tags, vec!["file:7".to_owned()]);
        assert!(editor_file_reference(text, &FilterEnv::default()).is_none());
        assert_eq!(file_uuids(text), vec!["u1".to_owned()]);
    }

    #[test]
    fn image_secure_replaces_remote_images() {
        let root = std::env::temp_dir().join("rupal-filter-image-secure");
        let _ = std::fs::create_dir_all(root.join("files"));
        let _ = std::fs::write(root.join("files/a b.png"), b"PNG");
        let env = FilterEnv {
            base_path: "/".into(),
            site_root: Some(root),
            scheme_and_host: Some("http://example.com".into()),
            public_files: None,
            error_icon: None,
            files: None,
        };
        let is_image = |b: &[u8]| b == b"PNG";
        let out = html_image_secure(
            "<img src=\"http://example.com/files/a%20b.png\"><img src=\"https://other.org/x.png\" class=\"c\">",
            &env,
            &is_image,
        )
        .unwrap_or_default();
        assert_eq!(
            out,
            "<img src=\"/files/a%20b.png\"><img src=\"/rupal/themes/rupal_base/images/image-removed.svg\" class=\"c filter-image-invalid\" alt=\"Image removed.\" title=\"This image has been removed. For security reasons, only images from the local domain are allowed.\" height=\"16\" width=\"16\">"
        );
    }
}
