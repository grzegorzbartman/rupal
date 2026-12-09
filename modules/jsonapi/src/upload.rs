//! `FileUpload`:
//! `handleFileUploadForNewResource()` (`POST /jsonapi/{type}/{bundle}/{field}`)
//! and `handleFileUploadForExistingResource()`
//! (`POST /jsonapi/{type}/{bundle}/{uuid}/{field}`): the body
//! (`application/octet-stream`) is the file, its name comes from the
//! `Content-Disposition` header (`ContentDispositionFilenameParser`).
//!
//! The order of PHP's checks is kept: `ReadOnlyModeMethodFilter` (405), the
//! `{entity}` converter (404), `_csrf_request_header_token`, the field
//! (404, or PHP's 500 of a field that does not reference files), the upload
//! access (`checkFileUploadAccess()`: create or update access of the entity
//! and edit access of the field; a basic_auth challenge for anonymous), the
//! file name (400), then `FileUploadHandler::handleFileUpload()` with the
//! validators of `FileValidatorSettingsTrait::getFileUploadValidators()`
//! (`FileNameLength`, `FileSizeLimit`, `FileExtension`, `FileIsImage` for
//! image fields; 422 "Unprocessable Entity: file validation failed.").
//! A new resource answers 201 with the temporary file; an existing resource
//! gets the file in its field (replaced for a single-value field, appended
//! otherwise), is validated (`EntityValidationTrait`, the field only) and
//! saved, and the response is the related route's document (PHP's
//! sub-request).

use std::sync::Arc;

use rupal_cache::CacheableMetadata;
use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_page::api::{ApiRequest, ApiResponse};
use rupal_php_compat::{PhpArray, Value};

use crate::document::{self, JsonApiError, href};
use crate::resource::{Entity, error_response, json_response};
use crate::resource_type::ResourceType;
use crate::write;

fn ierr(e: impl std::fmt::Display) -> JsonApiError {
    JsonApiError::new(500, e.to_string())
}

/// Handles one upload request.
pub async fn handle(req: &ApiRequest) -> ApiResponse {
    match run(req).await {
        Ok(r) => r,
        Err(e) => error_response(req, &e),
    }
}

/// `ContentDispositionFilenameParser::parseFilename()`: the base name of the
/// `filename="..."` parameter (400 for a missing header, a missing name and
/// the unsupported `filename*` form).
///
/// # Errors
///
/// PHP's `BadRequestHttpException` messages.
pub fn parse_filename(header: Option<&str>) -> Result<String, JsonApiError> {
    let Some(value) = header else {
        return Err(JsonApiError::new(
            400,
            "\"Content-Disposition\" header is required. A file name in the format \"filename=FILENAME\" must be provided.",
        ));
    };
    // `@\bfilename(?<star>\*?)=\"(?<filename>.+)\"@`: the first `filename`
    // at a word boundary that is followed by `="`, a non-empty name and a
    // later `"` (`.+` is greedy: up to the last `"`).
    let bytes = value.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut found = None;
    let mut from = 0;
    while let Some(pos) = value[from..].find("filename").map(|p| p + from) {
        from = pos + 1;
        if pos > 0 && word(bytes[pos - 1]) {
            continue;
        }
        let mut rest = &value[pos + "filename".len()..];
        let star = rest.starts_with('*');
        if star {
            rest = &rest[1..];
        }
        let Some(quoted) = rest.strip_prefix("=\"") else {
            continue;
        };
        // `.` does not match a newline.
        let line = quoted.split('\n').next().unwrap_or_default();
        match line.rfind('"') {
            Some(end) if end > 0 => {
                found = Some((star, line[..end].to_owned()));
                break;
            }
            _ => continue,
        }
    }
    let Some((star, filename)) = found else {
        return Err(JsonApiError::new(
            400,
            "No filename found in \"Content-Disposition\" header. A file name in the format \"filename=FILENAME\" must be provided.",
        ));
    };
    if star {
        return Err(JsonApiError::new(
            400,
            "The extended \"filename*\" format is currently not supported in the \"Content-Disposition\" header.",
        ));
    }
    Ok(basename(&filename))
}

/// PHP's `basename()` (`/` separators, trailing slashes ignored).
fn basename(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_owned()
}

/// `Bytes::toNumber()`: `1 KB` = 1024 (one copy, in rupal-file).
pub use rupal_file::upload::bytes_to_number;

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// The upload settings of a configurable file or image field.
struct FieldUpload {
    destination: String,
    extensions: String,
    max_filesize: String,
}

async fn field_upload(
    req: &ApiRequest,
    rt: &ResourceType,
    field: &str,
) -> Result<FieldUpload, JsonApiError> {
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let instance = storage
        .read(
            "",
            &format!("field.field.{}.{}.{field}", rt.entity_type_id, rt.bundle),
        )
        .await
        .map_err(ierr)?;
    let Some(Value::Array(instance)) = instance else {
        return Err(JsonApiError::new(
            501,
            format!("not implemented: JSON:API file uploads to the base field {field}"),
        ));
    };
    let field_storage = storage
        .read("", &format!("field.storage.{}.{field}", rt.entity_type_id))
        .await
        .map_err(ierr)?;
    let settings = |a: &PhpArray, k: &str| text(a.get("settings").and_then(|s| s.get(k)));
    let scheme = field_storage
        .as_ref()
        .and_then(Value::as_array)
        .map(|s| settings(s, "uri_scheme"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "public".to_owned());
    // FileItem::getUploadLocation(): the date tokens of `file_directory`
    // (`[date:custom:Y]-[date:custom:m]`) in the current user's time zone.
    let directory = settings(&instance, "file_directory");
    let directory = directory.trim_matches('/');
    let timezone = user_timezone(req).await?;
    let directory = rupal_module_file::replace_date_tokens(
        directory,
        req.request.services.time.request_time(),
        &timezone,
    )
    .map_err(|e| JsonApiError::new(501, format!("not implemented: {e}")))?;
    Ok(FieldUpload {
        destination: format!("{scheme}://{directory}"),
        extensions: settings(&instance, "file_extensions"),
        max_filesize: settings(&instance, "max_filesize"),
    })
}

/// The time zone of the current user (`users_field_data.timezone`), else
/// `system.date:timezone.default`.
async fn user_timezone(req: &ApiRequest) -> Result<String, JsonApiError> {
    use rupal_session::AccountInterface;
    let conn = &req.request.services.conn;
    let uid = i64::try_from(req.account.id()).unwrap_or(0);
    let own = conn
        .fetch_field(
            "SELECT [timezone] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(ierr)?
        .and_then(|v| v.to_php_string())
        .filter(|s| !s.is_empty());
    if let Some(tz) = own {
        return Ok(tz);
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let date = storage.read("", "system.date").await.map_err(ierr)?;
    Ok(date
        .as_ref()
        .and_then(|d| d.get("timezone"))
        .and_then(|t| t.get("default"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("UTC")
        .to_owned())
}

/// `file.settings:filename_sanitization` and `system.file:
/// allow_insecure_uploads` (`FileUploadSanitizeNameEvent` subscribers).
async fn sanitize_config(
    req: &ApiRequest,
) -> Result<rupal_file::upload::SanitizeConfig, JsonApiError> {
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let file = storage.read("", "file.settings").await.map_err(ierr)?;
    let system = storage.read("", "system.file").await.map_err(ierr)?;
    let get = |path: &[&str]| {
        let mut v = file.as_ref()?;
        for p in path {
            v = v.get(p)?;
        }
        Some(v.clone())
    };
    let flag = |path: &[&str]| {
        get(path)
            .as_ref()
            .is_some_and(rupal_typed_data::php::to_bool)
    };
    let config = rupal_file::upload::SanitizeConfig {
        filename_sanitization: rupal_file::upload::FilenameSanitization {
            transliterate: flag(&["filename_sanitization", "transliterate"]),
            replace_whitespace: flag(&["filename_sanitization", "replace_whitespace"]),
            replace_non_alphanumeric: flag(&["filename_sanitization", "replace_non_alphanumeric"]),
            deduplicate_separators: flag(&["filename_sanitization", "deduplicate_separators"]),
            lowercase: flag(&["filename_sanitization", "lowercase"]),
            replacement_character: get(&["filename_sanitization", "replacement_character"])
                .as_ref()
                .and_then(Value::as_str)
                .map_or_else(|| "-".to_owned(), str::to_owned),
        },
        allow_insecure_uploads: system
            .as_ref()
            .and_then(|s| s.get("allow_insecure_uploads"))
            .is_some_and(rupal_typed_data::php::to_bool),
    };
    if config.filename_sanitization.transliterate {
        return Err(JsonApiError::new(
            501,
            "not implemented: file.settings filename_sanitization.transliterate",
        ));
    }
    Ok(config)
}

/// The 403 of `ensureFileUploadAccess()` (an `AccessDeniedHttpException` of
/// the controller: basic_auth's challenge for anonymous).
async fn upload_denied(req: &ApiRequest, access: &rupal_access::AccessResult) -> JsonApiError {
    match write::challenge(req).await {
        Ok(Some(e)) => e,
        Ok(None) => JsonApiError::new(
            403,
            // `$reason .= ' ' . $access_result->getReason()`: also for an
            // empty reason.
            format!(
                "The current user is not permitted to upload a file for this field. {}",
                access.reason().unwrap_or_default()
            ),
        ),
        Err(e) => e,
    }
}

async fn run(req: &ApiRequest) -> Result<ApiResponse, JsonApiError> {
    // ReadOnlyModeMethodFilter: a routing exception (405).
    if write::read_only(req).await? {
        let url = format!("{}/admin/config/services/jsonapi", req.scheme_and_http_host);
        let mut e = JsonApiError::routing(
            405,
            format!(
                "JSON:API is configured to accept only read operations. Site administrators can configure this at {url}."
            ),
        );
        e.extra.headers.push(("allow".to_owned(), "GET".to_owned()));
        return Err(e);
    }
    let mut env = crate::controller::env(req).await.map_err(ierr)?;
    let type_name = text(req.route.default("resource_type"));
    let Some(rt) = env.repo.get(&type_name).cloned() else {
        return Err(JsonApiError::new(404, "Unknown resource type."));
    };
    let t = write::content_type(&rt)?;
    // The `{entity}` converter of the existing resource route (404).
    let existing = req.route.path().contains("{entity}");
    let entity: Option<ContentEntity> = if existing {
        let uuid = text(req.request.raw_parameters.get("entity"));
        let Some(Entity::Content(e)) = env
            .load_by_uuid(&rt.entity_type_id, &uuid)
            .await
            .map_err(ierr)?
        else {
            return Err(JsonApiError::routing(
                404,
                format!(
                    "The \"entity\" parameter was not converted for the path \"{}\" (route name: \"{}\")",
                    req.route.path(),
                    req.route_name
                ),
            ));
        };
        Some(*e)
    } else {
        None
    };
    // `_csrf_request_header_token`.
    let csrf = write::csrf_access(req).await?;
    if !csrf.is_allowed() {
        return Err(write::route_denied(req, &csrf).await);
    }
    // validateAndLoadFieldDefinition(): the internal name of a public one.
    let name = text(req.request.raw_parameters.get("file_field_name"));
    let internal = rt
        .public_field(&name)
        .map_or_else(|| name.clone(), |f| f.internal.clone());
    let Some(field) = rt.fields.iter().find(|f| f.internal == internal).cloned() else {
        return Err(JsonApiError::new(
            404,
            format!("Field \"{internal}\" does not exist."),
        ));
    };
    if field.target_type.as_deref() != Some("file") {
        // Symfony's `AccessDeniedException` (a `FileException`, not an HTTP
        // exception): PHP answers 500.
        return Err(JsonApiError::new(
            500,
            format!("The file \"{internal}\" is not a file field could not be accessed"),
        ));
    }
    // checkFileUploadAccess().
    let access = {
        let ctx = env.ctx();
        let entity_access = match &entity {
            Some(e) => rupal_entity::access::access(&ctx, e, "update", &env.account)
                .await
                .map_err(ierr)?,
            None => rupal_entity::access::create_access(t, Some(&rt.bundle), &env.account),
        };
        let field_access =
            rupal_entity::access::field_access(&ctx, t, "edit", &internal, &env.account, None)
                .await
                .map_err(ierr)?;
        entity_access.and_if(&field_access)
    };
    if !access.is_allowed() {
        return Err(upload_denied(req, &access).await);
    }
    let filename = parse_filename(req.request.header("content-disposition"))?;
    // content_moderation: the save of a
    // moderated entity is not ported.
    if entity.is_some()
        && rupal_entity::access::moderation_workflow(&req.request.services.conn, t.id, &rt.bundle)
            .await
            .map_err(ierr)?
            .is_some()
    {
        return Err(JsonApiError::new(
            501,
            "not implemented: JSON:API file uploads to a bundle moderated by content_moderation",
        ));
    }
    let settings = &req.request.services.settings;
    let upload_settings = field_upload(req, &rt, &internal).await?;
    let wrappers = Arc::new(
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            settings,
            req.site_root.clone(),
        ),
    );
    let fs = rupal_file::file_system::FileSystem::new(Arc::clone(&wrappers), settings);
    // InputStreamFileWriter::writeStreamToFile().
    let temp = fs
        .tempnam("temporary://", "file")
        .and_then(|uri| fs.local_path(&uri))
        .ok_or_else(|| ierr("Temporary file data could not be written"))?;
    std::fs::write(&temp, req.request.content.as_slice())
        .map_err(|_| ierr("Temporary file data could not be written"))?;
    let upload = rupal_file::uploaded::UploadedFile {
        original_name: filename.clone(),
        client_mime_type: "application/octet-stream".to_owned(),
        tmp_path: Some(temp.clone()),
        size: req.request.content.len() as u64,
        error: rupal_file::uploaded::UploadError::Ok,
    };
    // getFileUploadValidators(): the PHP upload limit, lowered by the
    // field's `max_filesize`.
    let mut max = settings.upload_limits.upload_max_size();
    if !upload_settings.max_filesize.is_empty() {
        max = max.min(bytes_to_number(&upload_settings.max_filesize));
    }
    let target = rupal_module_file::UploadTarget {
        destination: upload_settings.destination,
        extensions: upload_settings.extensions,
        max_filesize: max,
        is_image: field.field_type == "image",
        sanitize: sanitize_config(req).await?,
    };
    let uid = {
        use rupal_session::AccountInterface;
        i64::try_from(req.account.id()).unwrap_or(0)
    };
    let upload_ctx = rupal_module_file::UploadContext {
        conn: &req.request.services.conn,
        fs: &fs,
        time: req.request.services.time.as_ref(),
        uid,
    };
    let saved = rupal_module_file::save_upload_in_order(
        &upload_ctx,
        &target,
        &upload,
        rupal_module_file::ValidatorOrder::Api,
    )
    .await;
    let file = match saved {
        Ok(Ok(file)) => file,
        Ok(Err(messages)) => {
            let _ = std::fs::remove_file(&temp);
            let mut detail = "Unprocessable Entity: file validation failed.\n".to_owned();
            detail.push_str(
                &messages
                    .iter()
                    .map(|m| write::plain(m))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            return Err(JsonApiError::new(422, detail));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            return Err(ierr(e));
        }
    };
    match entity {
        None => new_resource(&mut env, req, file.fid).await,
        Some(entity) => existing_resource(&mut env, req, &rt, t, entity, &field, &file, &fs).await,
    }
}

/// The 201 document of the new (temporary) file.
async fn new_resource(
    env: &mut crate::resource::Env<'_>,
    req: &ApiRequest,
    fid: i64,
) -> Result<ApiResponse, JsonApiError> {
    let Some(file_rt) = env.repo.get_by("file", "file").cloned() else {
        return Err(ierr("no file resource type"));
    };
    let Some(Entity::Content(file)) = env.load_content("file", fid).await.map_err(ierr)? else {
        return Err(ierr("the saved file vanished"));
    };
    let data = env
        .normalize_content(&file_rt, &file, &std::collections::BTreeMap::new())
        .await
        .map_err(ierr)?;
    let uuid = file
        .get_value("uuid", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    let mut doc = PhpArray::new();
    doc.insert("jsonapi", document::jsonapi_member());
    doc.insert("data", data);
    let mut links = PhpArray::new();
    links.insert(
        "self",
        href(&format!(
            "{}/jsonapi/{}/{uuid}",
            req.scheme_and_http_host, file_rt.path
        )),
    );
    doc.insert("links", Value::Array(links));
    Ok(json_response(
        201,
        &Value::Array(doc),
        CacheableMetadata::new(),
    ))
}

/// `handleFileUploadForExistingResource()` after the upload: the field
/// item, validation, save and the related route's document.
#[allow(clippy::too_many_arguments)]
async fn existing_resource(
    env: &mut crate::resource::Env<'_>,
    req: &ApiRequest,
    rt: &ResourceType,
    t: &'static rupal_entity::entity_type::EntityTypeDefinition,
    mut entity: ContentEntity,
    field: &crate::resource_type::Field,
    file: &rupal_module_file::FileRecord,
    fs: &rupal_file::file_system::FileSystem,
) -> Result<ApiResponse, JsonApiError> {
    let mut item: Vec<(String, DbValue)> = vec![("target_id".to_owned(), DbValue::Int(file.fid))];
    if field.field_type == "image" {
        // ImageItem::preSave(): the size of the image.
        let info = fs
            .local_path(&file.uri)
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| rupal_file::image_info::image_info(&b));
        let size = |v: Option<u32>| v.map_or(DbValue::Null, |n| DbValue::Int(i64::from(n)));
        item.push(("alt".to_owned(), DbValue::Null));
        item.push(("title".to_owned(), DbValue::Null));
        item.push(("width".to_owned(), size(info.as_ref().map(|i| i.width))));
        item.push(("height".to_owned(), size(info.as_ref().map(|i| i.height))));
    }
    let items = if field.has_one {
        vec![item]
    } else {
        let mut items = entity.get(&field.internal).to_vec();
        items.push(item);
        items
    };
    entity.set(&field.internal, items);
    let storage = SqlContentEntityStorage::new(&req.request.services.conn, t)
        .await
        .map_err(ierr)?;
    write::validate(
        env,
        req,
        rt,
        t,
        &storage,
        &entity,
        Some(std::slice::from_ref(&field.internal)),
    )
    .await?;
    storage
        .save(&mut entity, &write::save_context(req))
        .await
        .map_err(ierr)?;
    // The sub-request of the related route (`GET`, no query, the cookies
    // and server values of the request).
    let uuid = entity
        .get_value("uuid", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    let route_name = format!("jsonapi.{}.{}.related", rt.type_name, field.public);
    let Some(entry) = req.request.services.routes.route_by_name(&route_name) else {
        return Err(ierr(format!("no route {route_name}")));
    };
    let path = entry
        .route
        .path()
        .replace("{entity}", &uuid)
        .replace("{related}", &field.public);
    let mut sub = (*req.request).clone();
    sub.method = "GET".to_owned();
    sub.request_uri.clone_from(&path);
    sub.query = PhpArray::new();
    sub.post = PhpArray::new();
    sub.content = Arc::new(Vec::new());
    let mut params = PhpArray::new();
    params.insert("entity", Value::str(&uuid));
    sub.raw_parameters = params;
    let sub = ApiRequest {
        route_name,
        route: entry.route.clone(),
        account: req.account.clone(),
        scheme_and_http_host: req.scheme_and_http_host.clone(),
        path,
        raw_query: String::new(),
        request: Arc::new(sub),
        exception: None,
        site_root: req.site_root.clone(),
    };
    let mut response = Box::pin(crate::controller::handle(
        crate::controller::Op::Related,
        &sub,
    ))
    .await;
    // The sub-request is a GET: PHP's `DynamicPageCacheSubscriber` handles
    // it and its `X-Drupal-Dynamic-Cache: MISS` stays on the response (the
    // entity save invalidated any earlier item). Rupal does not store the
    // sub-request's response in the dynamic page cache.
    let extension = rupal_config::DatabaseStorage::cached(&req.request.services.conn)
        .read("", "core.extension")
        .await
        .map_err(ierr)?;
    let dynamic_page_cache = extension
        .as_ref()
        .and_then(|e| e.get("module"))
        .and_then(|m| m.get("dynamic_page_cache"))
        .is_some();
    if dynamic_page_cache && response.status == 200 && !response.routing_exception {
        response
            .headers
            .push(("x-drupal-dynamic-cache".to_owned(), "MISS".to_owned()));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_disposition_filenames() {
        let name = |h: &str| parse_filename(Some(h)).map_err(|e| (e.status, e.detail));
        assert_eq!(name("file; filename=\"a.png\""), Ok("a.png".to_owned()));
        // Path information is stripped (RFC 6266 4.3).
        assert_eq!(
            name("file; filename=\"../../a b.png\""),
            Ok("a b.png".to_owned())
        );
        // `.+` is greedy: up to the last quote.
        assert_eq!(
            name("file; filename=\"a\"b.png\""),
            Ok("a\"b.png".to_owned())
        );
        // A word boundary: `not_a_filename` does not count.
        assert!(name("file; not_a_filename=\"a.png\"").is_err());
        assert_eq!(name("file; filename=\"\"").unwrap_err().0, 400);
        assert!(
            name("file; filename*=\"a.png\"")
                .unwrap_err()
                .1
                .starts_with("The extended")
        );
        assert!(
            parse_filename(None)
                .unwrap_err()
                .detail
                .starts_with("\"Content-Disposition\" header is required")
        );
    }

    #[test]
    fn byte_sizes() {
        assert_eq!(bytes_to_number("1 KB"), 1024);
        assert_eq!(bytes_to_number("2 MB"), 2 * 1024 * 1024);
        assert_eq!(bytes_to_number("1.5K"), 1536);
        assert_eq!(bytes_to_number("500"), 500);
        assert_eq!(bytes_to_number(""), 0);
    }
}
