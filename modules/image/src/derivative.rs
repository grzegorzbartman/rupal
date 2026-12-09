//! The `image.style_public` route: `ImageStyleDownloadController::deliver()`.
//!
//! The web server serves an existing derivative as a file; a missing one
//! reaches this controller (`PathProcessorImageStyles` in rupal-http strips
//! the file part from the path). The controller checks the `itok` token,
//! finds the source (also without the converted extension: `a.png.avif`
//! comes from `a.png`), takes the lock `image_style_deliver:<style>:<hash>`
//! in the `semaphore` table that PHP uses, generates the derivative with the
//! [`crate::toolkit`], writes it where PHP would (`file_chmod_file`), and
//! answers with the bytes like a public `BinaryFileResponse`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_file::file_system::{FileSystem, PrepareDirectory};
use rupal_file::stream_wrapper::StreamWrapperManager;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::toolkit::{DEFAULT_JPEG_QUALITY, ImageType};
use crate::{ImageStyle, text};

/// `\Drupal\image\Controller\ImageStyleDownloadController::deliver()`.
#[plugin(Controller, id = "Drupal\\image\\Controller\\ImageStyleDownloadController.deliver", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\image\\Controller\\ImageStyleDownloadController::deliver"),
})]
#[derive(Debug)]
pub struct ImageStyleDownloadController;

impl CreatePlugin<Controller> for ImageStyleDownloadController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ImageStyleDownloadController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "ImageStyleDownloadController without the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(deliver(ctx, request))
    }
}

/// The `file` part of the request path (`PathProcessorImageStyles` sets it
/// as the `file` query parameter): the decoded path after
/// `/<public path>/styles/<style>/<scheme>/`.
pub fn file_target(
    request_uri: &str,
    public_path: &str,
    style: &str,
    scheme: &str,
) -> Option<String> {
    let path = request_uri.split('?').next().unwrap_or_default();
    let decoded = rupal_routing::url_decode(path.as_bytes(), true);
    let decoded = String::from_utf8_lossy(&decoded).into_owned();
    let prefix = format!(
        "/{}/styles/{style}/{scheme}/",
        public_path.trim_matches('/')
    );
    decoded.strip_prefix(&prefix).map(str::to_owned)
}

/// `getUriWithoutConvertedExtension()`: `public://a/b.png.avif` gives
/// `public://a/b.png`; a file name without a second extension stays.
pub fn uri_without_converted_extension(uri: &str) -> String {
    let Some((scheme, target)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    let (dir, base) = match target.rsplit_once('/') {
        Some((d, b)) => (Some(d), b),
        None => (None, target),
    };
    // pathinfo(): the filename is the basename without the last extension.
    let filename = base.rsplit_once('.').map_or(base, |(f, _)| f);
    if filename.is_empty() || !filename.contains('.') {
        return uri.to_owned();
    }
    let mut out = format!("{scheme}://");
    if let Some(d) = dir.filter(|d| !d.is_empty() && *d != ".") {
        out.push_str(d);
        out.push('/');
    }
    out.push_str(filename);
    out
}

/// PHP `hash_equals()`: a comparison whose time does not depend on where
/// the strings differ.
fn hash_equals(known: &str, user: &str) -> bool {
    known.len() == user.len()
        && known
            .bytes()
            .zip(user.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

fn not_found() -> PageError {
    PageError::NotFound
}

fn text_response(status: u16, body: &str) -> ControllerResponse {
    ControllerResponse::Binary {
        status,
        headers: vec![("content-type".into(), "text/html; charset=utf-8".into())],
        body: body.as_bytes().to_vec(),
    }
}

async fn jpeg_quality(conn: &rupal_database::Connection) -> u8 {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    match storage.read("", "system.image.gd").await {
        Ok(Some(Value::Array(d))) => crate::number(d.get("jpeg_quality"))
            .and_then(|q| u8::try_from(q).ok())
            .unwrap_or(DEFAULT_JPEG_QUALITY),
        _ => DEFAULT_JPEG_QUALITY,
    }
}

/// `deliver()`.
async fn deliver(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let raw = |k: &str| text(request.raw_parameters.get(k));
    let (style_name, scheme) = (raw("image_style"), raw("scheme"));
    let settings = &request.services.settings;
    // `image.style_private` (`/system/files/styles/...`, required derivative
    // scheme `private`) or `image.style_public`.
    let private_route = ctx.request.route == "image.style_private";
    let prefix_path = if private_route {
        "system/files".to_owned()
    } else {
        // The URL path of public files (an absolute public path is served
        // below the path of `file_public_base_url`).
        settings
            .public_files_url_path()
            .unwrap_or_else(|| settings.public_files().to_string_lossy().into_owned())
    };
    let target =
        file_target(&request.request_uri, &prefix_path, &style_name, &scheme).unwrap_or_default();
    let wrappers = Arc::new(StreamWrapperManager::from_settings(
        settings,
        ctx.site_root.clone(),
    ));
    let image_uri = wrappers.normalize_uri(&format!("{scheme}://{target}"));
    let preview = text(ctx.config.value("image.settings", &["preview_image"]));
    let sample_image_uri = format!("{scheme}://{preview}");
    let scheme_valid = wrappers.is_valid_scheme(&scheme);
    // SA-CORE-2023-005: no `.` or `..` segments.
    if scheme_valid
        && let Some(normalized) = StreamWrapperManager::get_target(&image_uri)
        && normalized.split('/').any(|p| p == "." || p == "..")
    {
        return Err(not_found());
    }
    let Some(style) = crate::style(ctx, &style_name) else {
        return Err(not_found());
    };
    let token = text(request.query.get("itok"));
    let (key, salt) = (&ctx.config.private_key, &ctx.config.hash_salt);
    let token_is_valid = hash_equals(&style.path_token(&image_uri, key, salt), &token)
        || hash_equals(
            &style.path_token(&format!("{scheme}://{target}"), key, salt),
            &token,
        );
    let insecure = ctx
        .config
        .value("image.settings", &["allow_insecure_derivatives"])
        .is_some_and(rupal_typed_data::php::to_bool);
    let mut valid = scheme_valid;
    if !insecure
        || target
            .trim_start_matches(['\\', '/'])
            .starts_with("styles/")
    {
        valid = valid && token_is_valid;
    }
    if !valid {
        return Err(not_found());
    }
    let derivative_uri = style.build_uri(&image_uri);
    let derivative_scheme = StreamWrapperManager::get_scheme(&derivative_uri);
    let required = if private_route { "private" } else { "public" };
    if derivative_scheme != Some(required) {
        return Err(PageError::AccessDenied);
    }
    if private_route {
        // The hook_file_download() check of the source and a private
        // derivative file: not ported (`/system/files/{path}` of a private
        // source file is, in rupal-module-file `download`).
        return Err(PageError::NotImplemented(
            "private image style derivatives (image.style_private)".into(),
        ));
    }
    let fs = FileSystem::new(Arc::clone(&wrappers), settings);
    let exists = |uri: &str| fs.local_path(uri).is_some_and(|p| p.is_file());
    let mut source_uri = image_uri.clone();
    if image_uri != sample_image_uri && !exists(&image_uri) {
        // sourceImageExists(): public sources only (no private path check
        // needed: Rupal has no private files yet).
        let converted = uri_without_converted_extension(&image_uri);
        if converted != image_uri && exists(&converted) {
            source_uri = converted;
        } else {
            return Ok(text_response(
                404,
                "Error generating image, missing source file.",
            ));
        }
    }
    // The sample image of image style previews: the file below the site
    // root, else Rupal's own sample image.
    let source = if source_uri == sample_image_uri {
        Some(rupal_module_file::sample_image(&ctx.site_root, &target))
    } else {
        fs.local_path(&source_uri)
            .and_then(|p| std::fs::read(p).ok())
    };
    let lock = rupal_keyvalue::DatabaseLockBackend::new(
        Arc::clone(&request.services.conn),
        Arc::new(rupal_kernel::SystemTime),
    );
    let lock_name = format!(
        "image_style_deliver:{}:{}",
        style.name,
        rupal_component::crypt::hash_base64(source_uri.as_bytes())
    );
    let mut locked = false;
    if !exists(&derivative_uri) {
        locked = lock.acquire(&lock_name, 30.0).await.unwrap_or(false);
        if !locked {
            // ServiceUnavailableHttpException(3, ...).
            // FinalExceptionSubscriber with `error_level: hide` (the reference
            // site shows the verbose backtrace).
            let mut r = text_response(
                503,
                "The website encountered an unexpected error. Try again later.",
            );
            if let ControllerResponse::Binary { headers, .. } = &mut r {
                headers.push(("retry-after".into(), "3".into()));
            }
            return Ok(r);
        }
    }
    let result = if exists(&derivative_uri) {
        fs.local_path(&derivative_uri)
            .and_then(|p| std::fs::read(p).ok())
            .ok_or_else(|| "read".to_owned())
    } else {
        create_derivative(
            &style,
            &fs,
            source,
            &derivative_uri,
            jpeg_quality(&request.services.conn).await,
        )
    };
    if locked {
        let _ = lock.release(&lock_name).await;
    }
    match result {
        Ok(bytes) => {
            let mime = ImageType::sniff(&bytes).map_or("application/octet-stream", ImageType::mime);
            let modified = fs
                .local_path(&derivative_uri)
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| rupal_page_cache::page_cache::format_http_date(d.as_secs() as i64));
            let mut headers = vec![
                ("content-type".to_owned(), mime.to_owned()),
                ("content-length".to_owned(), bytes.len().to_string()),
                ("accept-ranges".to_owned(), "bytes".to_owned()),
                ("cache-control".to_owned(), "public".to_owned()),
            ];
            if let Some(m) = modified {
                headers.push(("last-modified".to_owned(), m));
            }
            Ok(ControllerResponse::Binary {
                status: 200,
                headers,
                body: bytes,
            })
        }
        Err(e) if e.starts_with("not implemented: ") => Err(PageError::NotImplemented(format!(
            "image derivative: {}",
            &e["not implemented: ".len()..]
        ))),
        Err(_) => Ok(text_response(500, "Error generating image.")),
    }
}

/// `ImageStyle::createDerivative()`: the directory (created, writable),
/// the effects, the file (`file_chmod_file`).
fn create_derivative(
    style: &ImageStyle,
    fs: &FileSystem,
    source: Option<Vec<u8>>,
    derivative_uri: &str,
    jpeg_quality: u8,
) -> Result<Vec<u8>, String> {
    let source = source.ok_or_else(|| "source".to_owned())?;
    let mut directory = fs.dirname(derivative_uri);
    if !fs.prepare_directory(
        &mut directory,
        PrepareDirectory::CREATE_DIRECTORY | PrepareDirectory::MODIFY_PERMISSIONS,
    ) {
        return Err("directory".into());
    }
    let (bytes, _) = style
        .create_derivative(&source, jpeg_quality)
        .map_err(|e| match e {
            crate::toolkit::ToolkitError::Unsupported(what) => format!("not implemented: {what}"),
            other => other.to_string(),
        })?;
    let path = fs
        .local_path(derivative_uri)
        .ok_or_else(|| "path".to_owned())?;
    // A temporary file in the same directory, then rename(): the web server
    // never serves a partly written derivative (PHP's GD writes in place, and
    // a concurrent request to nginx can get an empty file).
    let mut temp = path.clone().into_os_string();
    temp.push(format!(".rupal-{}", std::process::id()));
    std::fs::write(&temp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })?;
    fs.chmod(derivative_uri, None);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converted_extension() {
        assert_eq!(
            uri_without_converted_extension("public://a/b.png.avif"),
            "public://a/b.png"
        );
        assert_eq!(
            uri_without_converted_extension("public://a/b.png"),
            "public://a/b.png"
        );
        assert_eq!(
            uri_without_converted_extension("public://b.jpg.webp"),
            "public://b.jpg"
        );
    }

    #[test]
    fn file_part_of_the_path() {
        assert_eq!(
            file_target(
                "/sites/default/files/styles/thumbnail/public/pictures/a%20b.png.avif?itok=x",
                "sites/default/files",
                "thumbnail",
                "public"
            )
            .as_deref(),
            Some("pictures/a b.png.avif")
        );
    }
}
