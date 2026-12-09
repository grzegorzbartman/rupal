//! `FileThemeHooks::preprocessFileLink()` (the
//! `file_default` formatter of the media document type) and
//! `IconMimeTypes::getIconClass()`.

use rupal_component::html::escape;
use rupal_component::url_helper::encode_path;
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};

const PREPROCESS_FILE_LINK: &str = "Drupal\\file\\Hook\\FileThemeHooks:preprocessFileLink";

/// Registers the `file_link` preprocess.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    args.preprocess
        .register(PREPROCESS_FILE_LINK, |v, _| preprocess_file_link(v));
}

fn prop(file: &Value, name: &str) -> Option<Value> {
    match file {
        Value::Object(o) => o.props.get(name).cloned(),
        Value::Array(a) => a.get(name).cloned(),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        _ => String::new(),
    }
}

/// The public files path of the request's site (`file_public_path`,
/// default `sites/default/files`).
fn public_path() -> String {
    rupal_kernel::RequestContext::with(|c| c.settings.file_public_path.clone())
        .flatten()
        .map_or_else(
            || "sites/default/files".to_owned(),
            |p| p.to_string_lossy().trim_matches('/').to_owned(),
        )
}

/// `FileUrlGenerator::generate($uri)->toString()` for `public://` files
/// (relative to the base path `/`); other schemes keep their URI.
#[must_use]
pub fn file_url(uri: &str) -> String {
    match uri.strip_prefix("public://") {
        Some(target) => format!("/{}/{}", public_path(), encode_path(target)),
        None => uri.to_owned(),
    }
}

/// `FileThemeHooks::preprocessFileLink()`: the link (`type` attribute, the
/// description as text with the file name as `title`), the classes of the
/// MIME type and the size (`ByteSizeMarkup`).
pub fn preprocess_file_link(v: &mut PhpArray) {
    let file = v.get("file").cloned().unwrap_or(Value::Null);
    let uri = text(prop(&file, "uri").as_ref());
    let filename = text(prop(&file, "filename").as_ref());
    let mut mime = text(prop(&file, "filemime").as_ref());
    if mime.is_empty() {
        mime = "application/octet-stream".to_owned();
    }
    let description = text(v.get("description"));
    let (link_text, title) = if description.is_empty() {
        (filename.clone(), None)
    } else {
        (description, Some(filename.clone()))
    };
    let mut a = format!(
        "<a href=\"{}\" type=\"{}\"",
        escape(&file_url(&uri)),
        escape(&mime)
    );
    if let Some(t) = title {
        a.push_str(&format!(" title=\"{}\"", escape(&t)));
    }
    a.push('>');
    a.push_str(&escape(&link_text));
    a.push_str("</a>");
    let mut link = PhpArray::new();
    link.insert("#markup", Value::str(&a));
    v.insert("link", Value::Array(link));
    // Attributes: the template's `attributes` plus the classes.
    let mut attrs = match v.get("attributes") {
        Some(Value::Array(x)) => x.clone(),
        Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
        None => PhpArray::new(),
    };
    let mut classes = match attrs.get("class") {
        Some(Value::Array(c)) => c.clone(),
        Some(Value::String(s)) => {
            let mut c = PhpArray::new();
            c.push(Value::String(s.clone()));
            c
        }
        _ => PhpArray::new(),
    };
    for c in [
        "file".to_owned(),
        format!("file--mime-{}", mime.replace(['/', '.'], "-")),
        format!("file--{}", icon_class(&mime)),
    ] {
        classes.push(Value::str(&c));
    }
    attrs.insert("class", Value::Array(classes));
    v.insert("attributes", Value::Array(attrs));
    let with_size = !matches!(v.get("with_size"), Some(Value::Bool(false)));
    let size = match prop(&file, "filesize") {
        Some(Value::Int(i)) => Some(i),
        Some(Value::String(s)) => String::from_utf8_lossy(&s).trim().parse().ok(),
        _ => None,
    };
    let file_size = match size {
        Some(s) if with_size => {
            #[allow(clippy::cast_precision_loss)]
            let f = s as f64;
            rupal_file::upload::format_size(f)
        }
        _ => String::new(),
    };
    v.insert("file_size", Value::str(&file_size));
}

/// `IconMimeTypes::getIconClass()`.
#[must_use]
pub fn icon_class(mime: &str) -> &'static str {
    if let Some(generic) = generic_mime_type(mime) {
        return generic;
    }
    for category in ["audio", "image", "text", "video"] {
        if mime.starts_with(category) {
            return category;
        }
    }
    "general"
}

/// `IconMimeTypes::getGenericMimeType()`.
#[must_use]
pub fn generic_mime_type(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "application/msword"
        | "application/vnd.ms-word.document.macroEnabled.12"
        | "application/vnd.oasis.opendocument.text"
        | "application/vnd.oasis.opendocument.text-template"
        | "application/vnd.oasis.opendocument.text-master"
        | "application/vnd.oasis.opendocument.text-web"
        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        | "application/vnd.stardivision.writer"
        | "application/vnd.sun.xml.writer"
        | "application/vnd.sun.xml.writer.template"
        | "application/vnd.sun.xml.writer.global"
        | "application/vnd.wordperfect"
        | "application/x-abiword"
        | "application/x-applix-word"
        | "application/x-kword"
        | "application/x-kword-crypt" => "x-office-document",
        "application/vnd.ms-excel"
        | "application/vnd.ms-excel.sheet.macroEnabled.12"
        | "application/vnd.oasis.opendocument.spreadsheet"
        | "application/vnd.oasis.opendocument.spreadsheet-template"
        | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        | "application/vnd.stardivision.calc"
        | "application/vnd.sun.xml.calc"
        | "application/vnd.sun.xml.calc.template"
        | "application/vnd.lotus-1-2-3"
        | "application/x-applix-spreadsheet"
        | "application/x-gnumeric"
        | "application/x-kspread"
        | "application/x-kspread-crypt" => "x-office-spreadsheet",
        "application/vnd.ms-powerpoint"
        | "application/vnd.ms-powerpoint.presentation.macroEnabled.12"
        | "application/vnd.oasis.opendocument.presentation"
        | "application/vnd.oasis.opendocument.presentation-template"
        | "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        | "application/vnd.stardivision.impress"
        | "application/vnd.sun.xml.impress"
        | "application/vnd.sun.xml.impress.template"
        | "application/x-kpresenter" => "x-office-presentation",
        "application/zip"
        | "application/x-zip"
        | "application/stuffit"
        | "application/x-stuffit"
        | "application/x-7z-compressed"
        | "application/x-ace"
        | "application/x-arj"
        | "application/x-bzip"
        | "application/x-bzip-compressed-tar"
        | "application/x-compress"
        | "application/x-compressed-tar"
        | "application/x-cpio-compressed"
        | "application/x-deb"
        | "application/x-gzip"
        | "application/x-java-archive"
        | "application/x-lha"
        | "application/x-lhz"
        | "application/x-lzop"
        | "application/x-rar"
        | "application/x-rpm"
        | "application/x-tzo"
        | "application/x-tar"
        | "application/x-tarz"
        | "application/x-tgz" => "package-x-generic",
        "application/ecmascript"
        | "application/javascript"
        | "application/mathematica"
        | "application/vnd.mozilla.xul+xml"
        | "application/x-asp"
        | "application/x-awk"
        | "application/x-cgi"
        | "application/x-csh"
        | "application/x-m4"
        | "application/x-perl"
        | "application/x-php"
        | "application/x-ruby"
        | "application/x-shellscript"
        | "text/javascript"
        | "text/vnd.wap.wmlscript"
        | "text/x-emacs-lisp"
        | "text/x-haskell"
        | "text/x-literate-haskell"
        | "text/x-lua"
        | "text/x-makefile"
        | "text/x-matlab"
        | "text/x-python"
        | "text/x-sql"
        | "text/x-tcl" => "text-x-script",
        "application/xhtml+xml" => "text-html",
        "application/x-macbinary"
        | "application/x-ms-dos-executable"
        | "application/x-pef-executable" => "application-x-executable",
        "application/pdf"
        | "application/x-pdf"
        | "applications/vnd.pdf"
        | "text/pdf"
        | "text/x-pdf" => "application-pdf",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_classes_like_php() {
        assert_eq!(icon_class("text/plain"), "text");
        assert_eq!(icon_class("application/pdf"), "application-pdf");
        assert_eq!(icon_class("image/png"), "image");
        assert_eq!(icon_class("application/zip"), "package-x-generic");
        assert_eq!(icon_class("application/x-unknown"), "general");
        assert_eq!(icon_class("text/javascript"), "text-x-script");
    }
}
