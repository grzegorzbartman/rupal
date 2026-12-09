//! The image upload of the editor: the
//! `ckeditor5.upload_image` route (`/ckeditor5/upload-image/{editor}`,
//! `POST`, CSRF token): `CKEditor5ImageController::upload()` and its
//! `_custom_access` `imageUploadEnabledAccess()`. The upload is saved as a
//! temporary file entity in `<scheme>://<directory>` with the editor's
//! image upload settings (`getImageUploadValidators()`: the extensions of
//! the image types of `ckeditor5_imageUpload`, the maximum size); the
//! answer is `{"url", "uuid", "entity_type"}` with status 201. Rupal's
//! editor and CKEditor 5 post the file as `upload`.
//!
//! Not ported: scaling an image larger than the maximum dimensions
//! (`FileImageDimensions`, answers 501) and the lock of the file URI.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent,
};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `imageUploadEnabledAccess()`.
pub const ACCESS: &str =
    "\\Drupal\\ckeditor5\\Controller\\CKEditor5ImageController::imageUploadEnabledAccess";

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn arr(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

async fn load_editor(
    conn: &rupal_database::Connection,
    id: &str,
) -> Result<Option<PhpArray>, String> {
    match rupal_config::DatabaseStorage::cached(conn)
        .read("", &format!("editor.editor.{id}"))
        .await
        .map_err(|e| e.to_string())?
    {
        Some(Value::Array(a)) => Ok(Some(a)),
        _ => Ok(None),
    }
}

/// `CKEditor5ImageController::imageUploadEnabledAccess($editor)`: a
/// CKEditor 5 editor with image uploads on.
fn image_upload_access<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let id = text(args.raw_parameters.get("editor"));
        let Some(editor) = load_editor(args.conn, &id).await? else {
            return Ok(CustomAccess::Forbidden);
        };
        if text(editor.get("editor")) != "ckeditor5" {
            return Ok(CustomAccess::Forbidden);
        }
        let status = arr(editor.get("image_upload")).get("status").cloned();
        Ok(if status == Some(Value::Bool(true)) {
            CustomAccess::Allowed
        } else {
            CustomAccess::Forbidden
        })
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: ACCESS,
        module: "ckeditor5",
        check: image_upload_access,
    }
}

/// `Bytes::toNumber()`: a size with an optional unit (`2 MB`; one copy, in
/// rupal-file).
pub use rupal_file::upload::bytes_to_number;

/// The extensions of the image types that `ckeditor5_imageUpload` uploads
/// (`MimeTypes::getExtensions('image/' . $type)` of Symfony Mime).
#[must_use]
pub fn allowed_extensions(modules: &[String]) -> String {
    let defs = crate::definitions::definitions(modules).unwrap_or_default();
    let types: Vec<String> = defs
        .iter()
        .find(|d| d.id == "ckeditor5_imageUpload")
        .map(|d| {
            let image = arr(d.config.get("image"));
            let upload = arr(image.get("upload"));
            arr(upload.get("types"))
                .iter()
                .map(|(_, v)| text(Some(v)))
                .collect()
        })
        .unwrap_or_default();
    let mut out: Vec<&str> = Vec::new();
    for t in &types {
        let extensions: &[&str] = match t.as_str() {
            "jpeg" => &["jpg", "jpeg", "jpe", "jfif"],
            "png" => &["png"],
            "gif" => &["gif"],
            "webp" => &["webp"],
            "avif" => &["avif", "avifs"],
            _ => &[],
        };
        out.extend(extensions);
    }
    out.join(" ")
}

/// The upload sanitization settings (`file.settings`, `system.file`).
fn sanitize_config(ctx: &PageContext) -> rupal_file::upload::SanitizeConfig {
    let file_settings = |path: &[&str]| ctx.config.value("file.settings", path).cloned();
    let flag = |path: &[&str]| {
        file_settings(path)
            .as_ref()
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    rupal_file::upload::SanitizeConfig {
        filename_sanitization: rupal_file::upload::FilenameSanitization {
            transliterate: flag(&["filename_sanitization", "transliterate"]),
            replace_whitespace: flag(&["filename_sanitization", "replace_whitespace"]),
            replace_non_alphanumeric: flag(&["filename_sanitization", "replace_non_alphanumeric"]),
            deduplicate_separators: flag(&["filename_sanitization", "deduplicate_separators"]),
            lowercase: flag(&["filename_sanitization", "lowercase"]),
            replacement_character: file_settings(&[
                "filename_sanitization",
                "replacement_character",
            ])
            .map(|v| text(Some(&v)))
            .unwrap_or_else(|| "-".into()),
        },
        allow_insecure_uploads: ctx
            .config
            .value("system.file", &["allow_insecure_uploads"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
    }
}

/// `\Drupal\ckeditor5\Controller\CKEditor5ImageController::upload()`.
#[plugin(Controller, id = "Drupal\\ckeditor5\\Controller\\CKEditor5ImageController.upload", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\ckeditor5\\Controller\\CKEditor5ImageController::upload"),
})]
#[derive(Debug)]
pub struct ImageUploadController;

impl CreatePlugin<Controller> for ImageUploadController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ImageUploadController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "CKEditor5ImageController::upload() without the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(upload(ctx, request))
    }
}

/// A plain answer with a status (`HttpException`).
fn plain(status: u16, body: &str) -> ControllerResponse {
    ControllerResponse::Binary {
        status,
        headers: vec![("content-type".into(), "text/plain; charset=UTF-8".into())],
        body: body.as_bytes().to_vec(),
    }
}

async fn upload(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let setup = |e: String| PageError::Setup(e);
    let settings = &request.services.settings;
    let Some(upload) = request.files.get(&["upload"]) else {
        return Ok(plain(500, "Invalid file upload"));
    };
    if !upload.is_valid() {
        let message = upload.error_message(settings.upload_limits.upload_max_size());
        return Ok(plain(500, &message));
    }
    let id = text(request.raw_parameters.get("editor"));
    let conn = &request.services.conn;
    let editor = load_editor(conn, &id)
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    let image_upload = arr(editor.get("image_upload"));
    let destination = format!(
        "{}://{}",
        text(image_upload.get("scheme")),
        text(image_upload.get("directory"))
    );
    let max_size = text(image_upload.get("max_size"));
    let max_filesize = if max_size.is_empty() {
        settings.upload_limits.upload_max_size()
    } else {
        bytes_to_number(&max_size)
    };
    // FileImageDimensions with `maxDimensions`: an image above them is
    // scaled down by PHP (not ported).
    let dims = arr(image_upload.get("max_dimensions"));
    let max = |k: &str| text(dims.get(k)).parse::<u32>().ok().filter(|n| *n > 0);
    if let (Some(path), true) = (
        upload.tmp_path.as_ref(),
        max("width").is_some() || max("height").is_some(),
    ) && let Some(info) = std::fs::read(path)
        .ok()
        .and_then(|b| rupal_file::image_info::image_info(&b))
        && (max("width").is_some_and(|w| info.width > w)
            || max("height").is_some_and(|h| info.height > h))
    {
        return Err(PageError::NotImplemented(
            "scaling an uploaded image down to the editor's maximum dimensions".into(),
        ));
    }
    let wrappers = Arc::new(
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            settings,
            ctx.site_root.clone(),
        ),
    );
    let fs = rupal_file::file_system::FileSystem::new(wrappers, settings);
    let upload_ctx = rupal_module_file::UploadContext {
        conn,
        fs: &fs,
        time: request.services.time.as_ref(),
        uid: i64::try_from(ctx.account.uid).unwrap_or(0),
    };
    let target = rupal_module_file::UploadTarget {
        destination,
        extensions: allowed_extensions(&ctx.modules),
        max_filesize,
        is_image: false,
        sanitize: sanitize_config(ctx),
    };
    let file = match rupal_module_file::save_upload(&upload_ctx, &target, upload)
        .await
        .map_err(|e| setup(e.to_string()))?
    {
        Ok(file) => file,
        // UnprocessableEntityHttpException((string) $violations).
        Err(messages) => return Ok(plain(422, &messages.join("\n"))),
    };
    // createFileUrl(): FileUrlGenerator::generateString() (root-relative;
    // `file_public_base_url` respected).
    let url_ctx = rupal_file::stream_wrapper::UrlContext::new("http://localhost");
    let url = rupal_file::url::FileUrlGenerator::new(fs.stream_wrappers(), &url_ctx)
        .generate_string(&file.uri)
        .map_err(|e| setup(e.to_string()))?;
    let mut body = PhpArray::new();
    body.insert("url", Value::str(&url));
    body.insert("uuid", Value::str(&file.uuid));
    body.insert("entity_type", Value::str("file"));
    Ok(ControllerResponse::Binary {
        status: 201,
        headers: vec![
            ("cache-control".into(), "no-cache, private".into()),
            ("content-type".into(), "application/json".into()),
        ],
        body: rupal_page::json::encode(&Value::Array(body)).into_bytes(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_extensions() {
        assert_eq!(bytes_to_number("2 MB"), 2 * 1024 * 1024);
        assert_eq!(bytes_to_number("500"), 500);
        assert_eq!(bytes_to_number("1.5K"), 1536);
        let modules: Vec<String> = ["ckeditor5", "editor", "filter"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(allowed_extensions(&modules), "jpg jpeg jpe jfif png gif");
    }
}
