//! The file module (first part): file entities made
//! from uploads, their usage, the upload validators and the upload location
//! tokens; [`managed`] holds the input logic of the `managed_file` element
//! of a single-value file or image widget.
//!
//! PHP: `FileUploadHandler::handleFileUpload()`, `FileUsageBase::add()`
//! (a used file becomes permanent), `File::delete()`,
//! `FileFieldItemList::postSave()` (in rupal-entity `save`),
//! `FileItem::getUploadLocation()`, `ImageItem::getUploadValidators()`.

rupal_hook::module!("file");

pub mod cron;
pub mod delete;
pub mod download;
pub mod managed;
pub mod settings_form;
pub mod theme;
pub mod theme_settings;
pub mod toolkit;
pub mod widget;

/// Rupal's own sample image of image style previews (800 x 600 PNG, drawn
/// for Rupal). `image.settings:preview_image` keeps
/// Drupal's path (`core/modules/image/sample.png`, data compatible with
/// PHP); without that file below the site root this image is served.
pub const SAMPLE_IMAGE: &[u8] = include_bytes!("../files/sample.png");

/// The bytes of the preview sample image `path` (`image.settings:
/// preview_image`): the file below the site root `root` when it exists, else
/// [`SAMPLE_IMAGE`]. A path below `core/` is Drupal's file: without the
/// `drupal-themes` feature it is not read, the image is Rupal's.
pub fn sample_image(root: &std::path::Path, path: &str) -> Vec<u8> {
    let path = path.trim_start_matches('/');
    #[cfg(not(feature = "drupal-themes"))]
    if path.starts_with("core/") {
        return SAMPLE_IMAGE.to_vec();
    }
    std::fs::read(root.join(path)).unwrap_or_else(|_| SAMPLE_IMAGE.to_vec())
}

use rupal_database::{Args, Connection, Value as DbValue};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_file::file_system::{FileExists, FileSystem, PrepareDirectory};
use rupal_file::upload::{FileCandidate, FileConstraint, SanitizeConfig};
use rupal_file::uploaded::UploadedFile;
use rupal_kernel::TimeInterface;
use rupal_php_compat::Value;

/// Errors of the file module.
#[derive(Debug, thiserror::Error)]
pub enum FileModuleError {
    /// A database error.
    #[error("database: {0}")]
    Database(String),
    /// A file system error (`FileWriteException`, ...).
    #[error("file: {0}")]
    File(String),
    /// Something that is not ported.
    #[error("not implemented: {0}")]
    NotImplemented(String),
}

fn db(e: impl std::fmt::Display) -> FileModuleError {
    FileModuleError::Database(e.to_string())
}

/// A `file_managed` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    /// `fid`.
    pub fid: i64,
    /// `uuid`.
    pub uuid: String,
    /// `uid` (owner).
    pub uid: i64,
    /// `filename`.
    pub filename: String,
    /// `uri`.
    pub uri: String,
    /// `filemime`.
    pub filemime: String,
    /// `filesize`.
    pub filesize: i64,
    /// `status` (0 temporary, 1 permanent).
    pub status: i64,
    /// `created`.
    pub created: i64,
    /// `changed`.
    pub changed: i64,
}

impl FileRecord {
    /// `isTemporary()`.
    pub fn is_temporary(&self) -> bool {
        self.status == 0
    }
}

fn int(v: &DbValue) -> i64 {
    v.to_php_string().and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// Text of a column (`uri` is a binary column on MySQL: bytes).
fn text(v: &DbValue) -> String {
    v.to_php_string().unwrap_or_default()
}

/// `File::loadMultiple()` (rows only, in the order of `fids`).
///
/// # Errors
///
/// A database error.
pub async fn load_multiple(
    conn: &Connection,
    fids: &[i64],
) -> Result<Vec<FileRecord>, FileModuleError> {
    let mut out = Vec::new();
    for fid in fids {
        if let Some(f) = load(conn, *fid).await? {
            out.push(f);
        }
    }
    Ok(out)
}

/// `File::load()`.
///
/// # Errors
///
/// A database error.
pub async fn load(conn: &Connection, fid: i64) -> Result<Option<FileRecord>, FileModuleError> {
    let mut args = Args::new();
    args.add(":fid", fid);
    let rows = conn
        .fetch_all(
            "SELECT [fid], [uuid], [uid], [filename], [uri], [filemime], [filesize], [status], [created], [changed] FROM {file_managed} WHERE [fid] = :fid",
            &args,
        )
        .await
        .map_err(db)?;
    Ok(rows.first().map(|r| {
        let g = |k: &str| r.get(k).cloned().unwrap_or(DbValue::Null);
        FileRecord {
            fid: int(&g("fid")),
            uuid: text(&g("uuid")),
            uid: int(&g("uid")),
            filename: text(&g("filename")),
            uri: text(&g("uri")),
            filemime: text(&g("filemime")),
            filesize: int(&g("filesize")),
            status: int(&g("status")),
            created: int(&g("created")),
            changed: int(&g("changed")),
        }
    }))
}

/// `File::delete()`: the file on disk (`File::preDelete()`), its usage and
/// its row; invalidates `file:<fid>` and `file_list`.
///
/// # Errors
///
/// A database error.
pub async fn delete(
    conn: &Connection,
    fs: &FileSystem,
    file: &FileRecord,
) -> Result<(), FileModuleError> {
    // FileSystem::delete() of a missing file is not an error for PHP here.
    let _ = fs.delete(&file.uri);
    let mut args = Args::new();
    args.add(":fid", file.fid);
    conn.query("DELETE FROM {file_usage} WHERE [fid] = :fid", &args)
        .await
        .map_err(db)?;
    conn.query("DELETE FROM {file_managed} WHERE [fid] = :fid", &args)
        .await
        .map_err(db)?;
    rupal_cache::invalidate_tags_now(conn, &[format!("file:{}", file.fid), "file_list".into()])
        .await
        .map_err(db)?;
    rupal_entity::memory_cache::reset_cache(conn, "file", &[file.fid]).await;
    Ok(())
}

/// `MimeTypeGuesser` of Drupal for the extensions of image and common file
/// fields (`ExtensionMimeTypeGuesser`'s map); other extensions:
/// `application/octet-stream`.
pub fn mime_type(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" | "pps" => "application/vnd.ms-powerpoint",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "mp3" => "audio/mpeg",
        "wav" => "audio/x-wav",
        "aac" => "audio/aac",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// `file_icon_class()` / `IconMimeTypes::getIconClass()` (the full MIME
/// map: [`theme::icon_class`]).
#[must_use]
pub fn icon_class(mime: &str) -> &'static str {
    theme::icon_class(mime)
}

/// The `[date:custom:<format>]` tokens of an upload location
/// (`FileItem::doGetUploadLocation()` → `token.replace()` without data: the
/// request time in the current timezone). Other tokens are not ported.
///
/// # Errors
///
/// [`FileModuleError::NotImplemented`] for another token.
pub fn replace_date_tokens(
    text: &str,
    timestamp: i64,
    timezone: &str,
) -> Result<String, FileModuleError> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find(']') else {
            out.push_str(&rest[start..]);
            return Ok(out);
        };
        let token = &rest[start + 1..start + end];
        let Some(format) = token.strip_prefix("date:custom:") else {
            return Err(FileModuleError::NotImplemented(format!(
                "upload location token [{token}]"
            )));
        };
        let settings = rupal_component::datetime::Settings::default();
        let value = rupal_component::datetime::DateTimePlus::create_from_timestamp(
            timestamp,
            Some(timezone),
            &settings,
        )
        .ok()
        .and_then(|d| d.format(format))
        .unwrap_or_default();
        out.push_str(&value);
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// What an upload is checked against and where it goes (the
/// `#upload_validators` and `#upload_location` of the element).
#[derive(Debug, Clone)]
pub struct UploadTarget {
    /// The destination directory URI (`public://pictures/2026-01`).
    pub destination: String,
    /// `FileExtension`: allowed extensions (space-separated).
    pub extensions: String,
    /// `FileSizeLimit`: bytes (`max_filesize` or the upload limit).
    pub max_filesize: u64,
    /// `FileIsImage` (image fields).
    pub is_image: bool,
    /// `file.settings` / `system.file` sanitization.
    pub sanitize: SanitizeConfig,
}

/// The context of an upload.
#[allow(missing_debug_implementations)]
pub struct UploadContext<'a> {
    /// The database.
    pub conn: &'a Connection,
    /// `file_system`.
    pub fs: &'a FileSystem,
    /// `datetime.time`.
    pub time: &'a dyn TimeInterface,
    /// The current user.
    pub uid: i64,
}

/// `FileUploadHandler::handleFileUpload()` with `FileExists::Rename` (the
/// form uploader): `Ok(Ok(file))` for a saved temporary file, `Ok(Err(msgs))`
/// for violations (HTML messages).
///
/// # Errors
///
/// A database or file system error.
pub async fn save_upload(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    upload: &UploadedFile,
) -> Result<Result<FileRecord, Vec<String>>, FileModuleError> {
    save_upload_in_order(ctx, target, upload, ValidatorOrder::Form).await
}

/// The order of the upload validators (the keys of the validators array
/// that PHP's `FileValidator` walks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatorOrder {
    /// A form element's `#upload_validators` (`FileExtension`,
    /// `FileSizeLimit`, then `FileNameLength`, `FileIsImage`).
    Form,
    /// `FileValidatorSettingsTrait::getFileUploadValidators()` of the
    /// JSON:API and REST uploads: `FileNameLength`, `FileSizeLimit`,
    /// `FileExtension` (none for an empty extension list:
    /// `handleExtensionValidation()` allows every extension), `FileIsImage`.
    Api,
}

/// [`save_upload`] with the validator order of the caller.
///
/// # Errors
///
/// A database or file system error.
pub async fn save_upload_in_order(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    upload: &UploadedFile,
    order: ValidatorOrder,
) -> Result<Result<FileRecord, Vec<String>>, FileModuleError> {
    save_upload_impl(ctx, target, upload, order, None, &mut Vec::new()).await
}

/// The image toolkit's `scale($width, $height)` + `save()` for
/// [`ImageDimensions`] (a missing side is computed from the aspect ratio;
/// no upscale, the image is saved again even when it keeps its size): the
/// new bytes, width and height, `None` when it fails.
pub type ImageScaler = fn(&[u8], Option<u32>, Option<u32>) -> Option<(Vec<u8>, u32, u32)>;

/// A `max_resolution`/`min_resolution` value: `WxH`, `800x` or `x600`
/// (the raw value is printed by the messages and the help text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    /// The setting as stored (`800x`).
    pub raw: String,
    /// The width, `None` for an empty side.
    pub width: Option<u32>,
    /// The height, `None` for an empty side.
    pub height: Option<u32>,
}

impl Resolution {
    /// `$image->getWidth() > $width || $image->getHeight() > $height` of
    /// the validator: PHP compares an empty side as a string (`'600' > ''`
    /// is true), so an image is always above a one-sided maximum.
    #[must_use]
    pub fn exceeded_by(&self, w: u32, h: u32) -> bool {
        self.width.is_none_or(|mw| w > mw) || self.height.is_none_or(|mh| h > mh)
    }

    /// `$image->getWidth() < $width || $image->getHeight() < $height`:
    /// an empty side is never larger (`'600' < ''` is false).
    #[must_use]
    pub fn larger_than(&self, w: u32, h: u32) -> bool {
        self.width.is_some_and(|nw| w < nw) || self.height.is_some_and(|nh| h < nh)
    }
}

/// `FileImageDimensions` of an image field (`max_resolution`,
/// `min_resolution` as `WxH`, `800x` or `x600`).
#[derive(Debug, Clone)]
pub struct ImageDimensions {
    /// `maxDimensions`.
    pub max: Option<Resolution>,
    /// `minDimensions`.
    pub min: Option<Resolution>,
    /// The image toolkit's `Image::scale($width, $height)` and `save()`:
    /// the new file bytes and dimensions, `None` when it fails.
    pub scale: ImageScaler,
}

impl ImageDimensions {
    /// `''` or `0`: `Some(None)`; `WxH` with one or both sides set:
    /// `Some(Some(..))`; any other value (`x`, `800`, `0x600`): `None`
    /// (not ported).
    #[must_use]
    pub fn parse(value: &str) -> Option<Option<Resolution>> {
        if value.is_empty() || value == "0" {
            return Some(None);
        }
        let (w, h) = value.split_once('x')?;
        let side = |s: &str| -> Option<Option<u32>> {
            if s.is_empty() {
                return Some(None);
            }
            match s.parse::<u32>() {
                Ok(n) if n > 0 && !s.starts_with(['0', '+']) => Some(Some(n)),
                _ => None,
            }
        };
        let (width, height) = (side(w)?, side(h)?);
        if width.is_none() && height.is_none() {
            return None;
        }
        Some(Some(Resolution {
            raw: value.to_owned(),
            width,
            height,
        }))
    }

    /// `FileImageDimensionsConstraintValidator::validate()` on the bytes of
    /// a valid image: the scaled bytes (when the image was resized), the
    /// status message and the violations (HTML).
    #[must_use]
    pub fn validate(
        &self,
        bytes: &[u8],
        width: u32,
        height: u32,
    ) -> (Option<Vec<u8>>, Option<String>, Vec<String>) {
        let (mut w, mut h) = (width, height);
        let mut scaled = None;
        let mut status = None;
        let mut violations = Vec::new();
        if let Some(max) = &self.max
            && max.exceeded_by(w, h)
        {
            match (self.scale)(bytes, max.width, max.height) {
                Some((out, nw, nh)) => {
                    (w, h) = (nw, nh);
                    scaled = Some(out);
                    let new_size = format!(
                        "{}x{}",
                        placeholder(&w.to_string()),
                        placeholder(&h.to_string())
                    );
                    status = match (max.width, max.height) {
                        (Some(_), Some(_)) => Some(format!(
                            "The image was resized to fit within the maximum allowed dimensions of {} pixels. The new dimensions of the resized image are {new_size} pixels.",
                            placeholder(&max.raw),
                        )),
                        (None, Some(mh)) => Some(format!(
                            "The image was resized to fit within the maximum allowed height of {} pixels. The new dimensions of the resized image are {new_size} pixels.",
                            placeholder(&mh.to_string()),
                        )),
                        (Some(mw), None) => Some(format!(
                            "The image was resized to fit within the maximum allowed width of {} pixels. The new dimensions of the resized image are {new_size} pixels.",
                            placeholder(&mw.to_string()),
                        )),
                        (None, None) => None,
                    };
                }
                None => violations.push(
                    "The image exceeds the maximum allowed dimensions and an attempt to resize it failed."
                        .to_owned(),
                ),
            }
        }
        if let Some(min) = &self.min
            && min.larger_than(w, h)
        {
            let message = if scaled.is_some() {
                "The resized image is too small. The minimum dimensions are {d} pixels and after resizing, the image size will be {w}x{h} pixels."
            } else {
                "The image is too small. The minimum dimensions are {d} pixels and the image size is {w}x{h} pixels."
            };
            violations.push(
                message
                    .replace("{d}", &placeholder(&min.raw))
                    .replace("{w}", &placeholder(&w.to_string()))
                    .replace("{h}", &placeholder(&h.to_string())),
            );
        }
        (scaled, status, violations)
    }
}

/// [`save_upload`] of an image field with `FileImageDimensions`: status
/// messages (a resize) go to `statuses`.
///
/// # Errors
///
/// A database or file system error.
pub async fn save_upload_with_dimensions(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    upload: &UploadedFile,
    dimensions: Option<&ImageDimensions>,
    statuses: &mut Vec<String>,
) -> Result<Result<FileRecord, Vec<String>>, FileModuleError> {
    save_upload_impl(
        ctx,
        target,
        upload,
        ValidatorOrder::Form,
        dimensions,
        statuses,
    )
    .await
}

async fn save_upload_impl(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    upload: &UploadedFile,
    order: ValidatorOrder,
    dimensions: Option<&ImageDimensions>,
    statuses: &mut Vec<String>,
) -> Result<Result<FileRecord, Vec<String>>, FileModuleError> {
    let original = &upload.original_name;
    let mut size = upload.size;
    // UploadedFile::validate(): PHP upload errors.
    let Some(tmp) = upload.tmp_path.as_ref().filter(|_| upload.is_valid()) else {
        let msg = match upload.error {
            rupal_file::uploaded::UploadError::IniSize
            | rupal_file::uploaded::UploadError::FormSize => format!(
                "The file {} could not be saved because it exceeds {}, the maximum allowed size for uploads.",
                placeholder(original),
                placeholder(&rupal_file::upload::format_size(target.max_filesize as f64))
            ),
            rupal_file::uploaded::UploadError::Partial
            | rupal_file::uploaded::UploadError::NoFile => format!(
                "The file {} could not be saved because the upload did not complete.",
                placeholder(original)
            ),
            _ => format!(
                "The file {} could not be saved. An unknown error has occurred.",
                placeholder(original)
            ),
        };
        return Ok(Err(vec![msg]));
    };
    // FileUploadSanitizeNameEvent.
    let sanitized =
        rupal_file::upload::sanitize_filename(original, &target.extensions, &target.sanitize, None)
            .map_err(|e| FileModuleError::File(e.to_string()))?;
    let filename = sanitized.filename;
    let mime = mime_type(&filename);
    let mut dir = target.destination.clone();
    if !ctx
        .fs
        .prepare_directory(&mut dir, PrepareDirectory::CREATE_DIRECTORY)
    {
        return Ok(Err(vec!["The file could not be uploaded.".into()]));
    }
    // A scheme root (`temporary://`, the destination of a `managed_file`
    // without `#upload_location`) keeps its `//`.
    let dest = if dir.ends_with("://") {
        format!("{dir}{filename}")
    } else {
        format!("{}/{filename}", dir.trim_end_matches('/'))
    };
    let Some(destination) = ctx
        .fs
        .get_destination_filename(&dest, FileExists::Rename)
        .map_err(|e| FileModuleError::File(e.to_string()))?
    else {
        return Err(FileModuleError::File(format!(
            "Destination file \"{dest}\" exists"
        )));
    };
    // FileValidator::validate() with the element's validators and
    // FileNameLength.
    let candidate = FileCandidate {
        filename: filename.clone(),
        uri: tmp.to_string_lossy().into_owned(),
        size: upload.size,
        temporary: true,
        new: true,
        space_used: 0,
    };
    let size_limit = (target.max_filesize > 0).then_some(FileConstraint::SizeLimit {
        file_limit: target.max_filesize,
        user_limit: 0,
    });
    let extension = FileConstraint::Extension(target.extensions.clone());
    let constraints: Vec<FileConstraint> = match order {
        ValidatorOrder::Form => std::iter::once(extension)
            .chain(size_limit)
            .chain(std::iter::once(FileConstraint::NameLength(240)))
            .collect(),
        ValidatorOrder::Api => std::iter::once(FileConstraint::NameLength(240))
            .chain(size_limit)
            .chain((!target.extensions.trim().is_empty()).then_some(extension))
            .collect(),
    };
    let mut violations = rupal_file::upload::validate(&candidate, &constraints);
    if target.is_image {
        let bytes = std::fs::read(tmp).map_err(|e| FileModuleError::File(e.to_string()))?;
        match toolkit::image_info(&bytes) {
            None => violations.push(
                "The image file is invalid or the image type is not allowed. Allowed types: png, jpeg, jpg, jpe, gif, webp, avif"
                    .into(),
            ),
            // FileImageDimensions (after FileIsImage in
            // ImageItem::getUploadValidators()): a resize writes the
            // temporary file and its size.
            Some(info) => {
                if let Some(d) = dimensions {
                    let (scaled, status, more) = d.validate(&bytes, info.width, info.height);
                    if let Some(out) = scaled {
                        std::fs::write(tmp, &out)
                            .map_err(|e| FileModuleError::File(e.to_string()))?;
                        size = out.len() as u64;
                    }
                    statuses.extend(status);
                    violations.extend(more);
                }
            }
        }
    }
    if !violations.is_empty() {
        return Ok(Err(violations));
    }
    if !ctx.fs.move_uploaded_file(tmp, &destination) {
        return Err(FileModuleError::File(
            "File upload error. Could not move uploaded file.".into(),
        ));
    }
    ctx.fs.chmod(&destination, None);
    let basename = destination
        .rsplit('/')
        .next()
        .unwrap_or(&filename)
        .to_owned();
    let t = rupal_entity::entity_type::entity_type("file")
        .ok_or_else(|| FileModuleError::Database("no file entity type".into()))?;
    let storage = SqlContentEntityStorage::new(ctx.conn, t)
        .await
        .map_err(db)?;
    let save_ctx = SaveContext {
        time: ctx.time,
        current_user: ctx.uid,
        default_langcode: "en",
    };
    let values = vec![
        ("uid".to_owned(), Value::Int(ctx.uid)),
        ("status".to_owned(), Value::Int(0)),
        ("uri".to_owned(), Value::str(&destination)),
        ("filename".to_owned(), Value::str(&basename)),
        ("filemime".to_owned(), Value::str(mime)),
        (
            "filesize".to_owned(),
            Value::Int(i64::try_from(size).unwrap_or(i64::MAX)),
        ),
    ];
    let mut entity = storage.create(&values, &save_ctx).await.map_err(db)?;
    let fid = storage.save(&mut entity, &save_ctx).await.map_err(db)?;
    load(ctx.conn, fid)
        .await?
        .map(Ok)
        .ok_or_else(|| FileModuleError::Database(format!("file {fid} vanished")))
}

/// The filename sanitization settings of the page's config
/// (`file.settings:filename_sanitization`, `system.file:
/// allow_insecure_uploads`) for [`UploadTarget::sanitize`].
#[must_use]
pub fn sanitize_config(ctx: &rupal_page::PageContext) -> SanitizeConfig {
    let file_settings = |path: &[&str]| ctx.config.value("file.settings", path).cloned();
    let flag = |path: &[&str]| {
        file_settings(path)
            .as_ref()
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    SanitizeConfig {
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
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "-".into()),
        },
        allow_insecure_uploads: ctx
            .config
            .value("system.file", &["allow_insecure_uploads"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
    }
}

fn placeholder(s: &str) -> String {
    format!(
        "<em class=\"placeholder\">{}</em>",
        rupal_component::html::escape(s)
    )
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("file", include_str!("../default_config/file.yml"));

// Update registrations of the module.
pub mod help;
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    fn halve(bytes: &[u8], w: Option<u32>, h: Option<u32>) -> Option<(Vec<u8>, u32, u32)> {
        Some((bytes[..1].to_vec(), w.unwrap_or(0) / 2, h.unwrap_or(0)))
    }

    fn fail(_: &[u8], _: Option<u32>, _: Option<u32>) -> Option<(Vec<u8>, u32, u32)> {
        None
    }

    fn keep(bytes: &[u8], _: Option<u32>, _: Option<u32>) -> Option<(Vec<u8>, u32, u32)> {
        Some((bytes.to_vec(), 100, 80))
    }

    fn res(v: &str) -> Option<Resolution> {
        ImageDimensions::parse(v).unwrap()
    }

    #[test]
    fn image_dimensions_parse_like_the_field_settings() {
        assert_eq!(ImageDimensions::parse(""), Some(None));
        let r = |raw: &str, width, height| {
            Some(Some(Resolution {
                raw: raw.into(),
                width,
                height,
            }))
        };
        assert_eq!(
            ImageDimensions::parse("800x600"),
            r("800x600", Some(800), Some(600))
        );
        assert_eq!(ImageDimensions::parse("800x"), r("800x", Some(800), None));
        assert_eq!(ImageDimensions::parse("x600"), r("x600", None, Some(600)));
        assert_eq!(ImageDimensions::parse("x"), None);
        assert_eq!(ImageDimensions::parse("800"), None);
    }

    #[test]
    fn image_dimensions_resize_and_too_small_messages() {
        let d = ImageDimensions {
            max: res("100x100"),
            min: res("60x10"),
            scale: halve,
        };
        // FileImageDimensionsConstraintValidator: the resize message with
        // PHP's placeholders, then the resized image is too small.
        let (scaled, status, violations) = d.validate(b"xy", 200, 100);
        assert_eq!(scaled.as_deref(), Some(&b"x"[..]));
        assert_eq!(
            status.as_deref(),
            Some(
                "The image was resized to fit within the maximum allowed dimensions of <em class=\"placeholder\">100x100</em> pixels. The new dimensions of the resized image are <em class=\"placeholder\">50</em>x<em class=\"placeholder\">100</em> pixels."
            )
        );
        assert_eq!(
            violations,
            [
                "The resized image is too small. The minimum dimensions are <em class=\"placeholder\">60x10</em> pixels and after resizing, the image size will be <em class=\"placeholder\">50</em>x<em class=\"placeholder\">100</em> pixels."
            ]
        );
        let (scaled, status, violations) = d.validate(b"xy", 20, 20);
        assert!(scaled.is_none() && status.is_none());
        assert_eq!(
            violations,
            [
                "The image is too small. The minimum dimensions are <em class=\"placeholder\">60x10</em> pixels and the image size is <em class=\"placeholder\">20</em>x<em class=\"placeholder\">20</em> pixels."
            ]
        );
        let d = ImageDimensions {
            max: res("100x100"),
            min: None,
            scale: fail,
        };
        assert_eq!(
            d.validate(b"xy", 200, 100).2,
            [
                "The image exceeds the maximum allowed dimensions and an attempt to resize it failed."
            ]
        );
        // One side (`800x`): PHP compares the empty side as a string, so
        // every image is "too large", scaled (no upscale) and saved again,
        // with the width message; a one-sided minimum checks its side only.
        let d = ImageDimensions {
            max: res("800x"),
            min: res("x90"),
            scale: keep,
        };
        let (scaled, status, violations) = d.validate(b"xy", 100, 80);
        assert_eq!(scaled.as_deref(), Some(&b"xy"[..]));
        assert_eq!(
            status.as_deref(),
            Some(
                "The image was resized to fit within the maximum allowed width of <em class=\"placeholder\">800</em> pixels. The new dimensions of the resized image are <em class=\"placeholder\">100</em>x<em class=\"placeholder\">80</em> pixels."
            )
        );
        assert_eq!(
            violations,
            [
                "The resized image is too small. The minimum dimensions are <em class=\"placeholder\">x90</em> pixels and after resizing, the image size will be <em class=\"placeholder\">100</em>x<em class=\"placeholder\">80</em> pixels."
            ]
        );
        let d = ImageDimensions {
            max: res("x600"),
            min: res("50x"),
            scale: keep,
        };
        let (_, status, violations) = d.validate(b"xy", 100, 80);
        assert!(
            status
                .unwrap()
                .contains("maximum allowed height of <em class=\"placeholder\">600</em>")
        );
        assert!(violations.is_empty());
    }

    #[test]
    fn upload_location_date_tokens() {
        // 2026-01-01 00:00 UTC (the parity clock).
        assert_eq!(
            replace_date_tokens(
                "pictures/[date:custom:Y]-[date:custom:m]",
                1_767_225_600,
                "UTC"
            )
            .unwrap(),
            "pictures/2026-01"
        );
        // The current user's timezone decides the month at a boundary.
        assert_eq!(
            replace_date_tokens(
                "[date:custom:Y]-[date:custom:m]",
                1_767_225_599,
                "Europe/Berlin"
            )
            .unwrap(),
            "2026-01"
        );
        assert_eq!(
            replace_date_tokens("[date:custom:Y]-[date:custom:m]", 1_767_225_599, "UTC").unwrap(),
            "2025-12"
        );
        assert!(replace_date_tokens("[current-user:uid]", 0, "UTC").is_err());
        assert_eq!(replace_date_tokens("plain", 0, "UTC").unwrap(), "plain");
    }

    #[test]
    fn mime_and_icon_classes() {
        assert_eq!(mime_type("a.PNG"), "image/png");
        assert_eq!(mime_type("a.jpeg"), "image/jpeg");
        assert_eq!(mime_type("noext"), "application/octet-stream");
        assert_eq!(icon_class("image/png"), "image");
        assert_eq!(icon_class("application/pdf"), "application-pdf");
        // IconMimeTypes::getGenericMimeType(): archives are `package-x-generic`.
        assert_eq!(icon_class("application/zip"), "package-x-generic");
        assert_eq!(icon_class("application/x-unknown"), "general");
    }
}
