//! Private file downloads: the `system.files` route
//! (`/system/files/{path}`, `FileDownloadController::download()`) and the
//! `hook_file_download()` implementations of core that decide access and
//! headers.
//!
//! `PathProcessorFiles` (rupal-http) turns `/system/files/a/b.txt` into
//! `/system/files` with the query parameter `file=a/b.txt`. The controller
//! normalizes `<scheme>://<file>` (scheme `private` by default), answers 404
//! when the scheme is unknown or the file does not exist, then collects the
//! hook results in module order: any `-1` is a 403, no headers is a 403,
//! else a `BinaryFileResponse` with the merged headers (`Cache-Control:
//! private` unless a hook gave one), `Last-Modified` (the file's mtime) and
//! `Accept-Ranges: bytes`.
//!
//! The hooks, each only when its module is enabled:
//! - `system` (`SystemHooks::fileDownload()`): `.` or `..` segments: `-1`
//!   (SA-CORE-2023-005). `file_additional_public_schemes` is not read (no
//!   such scheme is registered in Rupal).
//! - `file` (`FileDownloadHook`): the `file_managed` row of the URI; a
//!   temporary file without usage of another owner: `-1`; no reference
//!   (`FileReferenceResolver`, rupal-entity `file_references()`): no
//!   opinion; `download` access of the file (view access of a referencing
//!   entity and its field): the file's download headers, else `-1`.
//! - `image` (`ImageHooks::fileDownload()`): `styles/<style>/<scheme>/...`
//!   derivatives (the original's hooks decide), the preview image.
//! - `editor` (`EditorHooks::fileDownload()`): files with `editor` usage
//!   (view access of a referencing entity).
//! - `config` (`ConfigHooks::fileDownload()`): `temporary://config.tar.gz`
//!   is answered as not implemented (501).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_entity::access::{EntityAccessContext, EntityAccessError};
use rupal_file::file_system::FileSystem;
use rupal_file::stream_wrapper::StreamWrapperManager;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `\Drupal\system\FileDownloadController::download()`.
#[plugin(Controller, id = "Drupal\\system\\FileDownloadController.download", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\FileDownloadController::download"),
})]
#[derive(Debug)]
pub struct FileDownloadController;

impl CreatePlugin<Controller> for FileDownloadController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for FileDownloadController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "FileDownloadController without the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(download(ctx, request))
    }
}

/// What one `hook_file_download()` implementation answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDownload {
    /// `NULL`: no opinion.
    Ignore,
    /// `-1`: access denied.
    Deny,
    /// Headers (names as the hook gives them).
    Headers(Vec<(String, String)>),
}

/// The merged result of all implementations (`invokeAll()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDownloadResult {
    /// One implementation answered `-1`.
    Denied,
    /// No implementation gave headers.
    NoHeaders,
    /// The merged headers, lower-case names, later modules win
    /// (`ResponseHeaderBag`).
    Headers(Vec<(String, String)>),
}

fn text(v: Option<&Value>) -> String {
    v.map(rupal_page::context::php_text).unwrap_or_default()
}

fn access_error(e: EntityAccessError) -> PageError {
    match e {
        EntityAccessError::Unsupported(what) => {
            PageError::NotImplemented(format!("file download access: {what}"))
        }
        other => PageError::Setup(other.to_string()),
    }
}

fn db_error(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// The account of the page as an access account.
async fn access_account(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
) -> Result<rupal_access::Account, PageError> {
    let session = rupal_session::UserSession {
        uid: ctx.account.uid,
        roles: ctx.account.roles.clone(),
        ..rupal_session::UserSession::anonymous()
    };
    rupal_access::Account::load(
        conn,
        session,
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(db_error)
}

/// `$file->getDownloadHeaders()`.
fn download_headers(file: &rupal_entity::save::ContentEntity) -> Vec<(String, String)> {
    let value = |field: &str| {
        file.get_value(field, "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    vec![
        ("Content-Type".into(), value("filemime")),
        ("Content-Length".into(), value("filesize")),
        ("Cache-Control".into(), "private".into()),
    ]
}

/// `FileRepository::loadByUri()`: the file entity whose URI is exactly `uri`.
async fn load_by_uri(
    conn: &rupal_database::Connection,
    uri: &str,
) -> Result<Option<rupal_entity::save::ContentEntity>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [fid], [uri] FROM {file_managed} WHERE [uri] = :uri ORDER BY [fid]",
            &rupal_database::args![":uri" => uri],
        )
        .await
        .map_err(db_error)?;
    let Some(fid) = rows.iter().find_map(|r| {
        (r.get("uri").and_then(DbValue::to_php_string).as_deref() == Some(uri))
            .then(|| r.get("fid").and_then(DbValue::as_i64))
            .flatten()
    }) else {
        return Ok(None);
    };
    let Some(t) = rupal_entity::entity_type::entity_type("file") else {
        return Ok(None);
    };
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(db_error)?;
    storage.load_entity(fid).await.map_err(db_error)
}

/// The `file_usage` rows of a file for one module: `(type, id)`.
async fn usage(
    conn: &rupal_database::Connection,
    fid: i64,
    module: &str,
) -> Result<Vec<(String, i64)>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [type], [id] FROM {file_usage} WHERE [fid] = :fid AND [module] = :module AND [count] > 0 ORDER BY [type], [id]",
            &rupal_database::args![":fid" => fid, ":module" => module],
        )
        .await
        .map_err(db_error)?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            Some((
                r.get("type").and_then(DbValue::to_php_string)?,
                r.get("id").and_then(DbValue::to_php_string)?.parse().ok()?,
            ))
        })
        .collect())
}

/// What the file hooks need.
struct Hooks<'a> {
    ctx: &'a PageContext,
    snapshot: Option<Arc<rupal_kernel::RegistrySnapshot>>,
    conn: &'a rupal_database::Connection,
    account: rupal_access::Account,
    fs: FileSystem,
}

impl Hooks<'_> {
    fn entity_ctx(&self) -> EntityAccessContext<'_> {
        EntityAccessContext {
            conn: self.conn,
            hooks: self.snapshot.as_ref().map(|s| s.hooks()),
            multilingual: false,
            content_moderation: self.ctx.module_exists("content_moderation"),
        }
    }

    /// `SystemHooks::fileDownload()`.
    fn system(uri: &str) -> FileDownload {
        if let Some(target) = StreamWrapperManager::get_target(uri)
            && target.split('/').any(|p| p == "." || p == "..")
        {
            return FileDownload::Deny;
        }
        FileDownload::Ignore
    }

    /// `FileDownloadHook::__invoke()`.
    async fn file(&self, uri: &str) -> Result<FileDownload, PageError> {
        let Some(file) = load_by_uri(self.conn, uri).await? else {
            return Ok(FileDownload::Ignore);
        };
        let fid = file.id().unwrap_or(0);
        let owner = file
            .get_value("uid", "target_id")
            .and_then(DbValue::to_php_string)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let permanent = file
            .get_value("status", "value")
            .and_then(DbValue::to_php_string)
            .is_some_and(|s| s == "1");
        let own = owner == self.ctx.account.uid;
        if !permanent {
            let any_usage = self
                .conn
                .fetch_field(
                    "SELECT 1 FROM {file_usage} WHERE [fid] = :fid AND [count] > 0",
                    &rupal_database::args![":fid" => fid],
                )
                .await
                .map_err(db_error)?
                .is_some();
            if !any_usage && !own {
                return Ok(FileDownload::Deny);
            }
        }
        let actx = self.entity_ctx();
        let references = rupal_entity::access::file_references(&actx, fid)
            .await
            .map_err(access_error)?;
        if references.is_empty() && (permanent || !own) {
            return Ok(FileDownload::Ignore);
        }
        let access = rupal_entity::access::access(&actx, &file, "download", &self.account)
            .await
            .map_err(access_error)?;
        if !access.is_allowed() {
            return Ok(FileDownload::Deny);
        }
        Ok(FileDownload::Headers(download_headers(&file)))
    }

    /// `EditorHooks::fileDownload()`.
    async fn editor(&self, uri: &str) -> Result<FileDownload, PageError> {
        let Some(file) = load_by_uri(self.conn, uri).await? else {
            return Ok(FileDownload::Ignore);
        };
        let fid = file.id().unwrap_or(0);
        let editor_usage = usage(self.conn, fid, "editor").await?;
        let owner = file
            .get_value("uid", "target_id")
            .and_then(DbValue::to_php_string)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let permanent = file
            .get_value("status", "value")
            .and_then(DbValue::to_php_string)
            .is_some_and(|s| s == "1");
        if editor_usage.is_empty() && (permanent || owner != self.ctx.account.uid) {
            return Ok(FileDownload::Ignore);
        }
        if permanent {
            let actx = self.entity_ctx();
            let mut accessible = false;
            for (type_id, id) in &editor_usage {
                let Some(t) = rupal_entity::entity_type::entity_type(type_id) else {
                    return Err(PageError::NotImplemented(format!(
                        "editor file usage by the entity type {type_id}"
                    )));
                };
                let storage = rupal_entity::sql::SqlContentEntityStorage::new(self.conn, t)
                    .await
                    .map_err(db_error)?;
                if let Some(entity) = storage.load_entity(*id).await.map_err(db_error)?
                    && rupal_entity::access::access(&actx, &entity, "view", &self.account)
                        .await
                        .map_err(access_error)?
                        .is_allowed()
                {
                    accessible = true;
                    break;
                }
            }
            if !accessible {
                return Ok(FileDownload::Deny);
            }
        }
        Ok(FileDownload::Headers(download_headers(&file)))
    }

    /// `ImageHooks::fileDownload()`.
    async fn image(&self, uri: &str) -> Result<FileDownload, PageError> {
        let path = StreamWrapperManager::get_target(uri).unwrap_or_default();
        if path.starts_with("styles/") {
            let args: Vec<&str> = path.split('/').skip(3).collect();
            let scheme = StreamWrapperManager::get_scheme(uri).unwrap_or_default();
            let mut original_uri = format!("{scheme}://{}", args.join("/"));
            let bytes = self.fs.local_path(uri).and_then(|p| std::fs::read(p).ok());
            if let Some(info) = bytes.as_deref().and_then(crate::toolkit::image_info) {
                let exists = |u: &str| self.fs.local_path(u).is_some_and(|p| p.is_file());
                if !exists(&original_uri) {
                    let converted = uri_without_converted_extension(&original_uri);
                    if converted != original_uri && exists(&converted) {
                        original_uri = converted;
                    }
                }
                let result = Box::pin(self.invoke_all(&original_uri)).await?;
                if let FileDownloadResult::Headers(_) = result {
                    return Ok(FileDownload::Headers(vec![
                        ("Content-Type".into(), info.mime.to_owned()),
                        (
                            "Content-Length".into(),
                            bytes.map(|b| b.len()).unwrap_or(0).to_string(),
                        ),
                    ]));
                }
            }
            return Ok(FileDownload::Deny);
        }
        let sample = text(self.ctx.config.value("image.settings", &["preview_image"]));
        if !sample.is_empty() && path == sample {
            let bytes = Some(crate::sample_image(&self.ctx.site_root, &sample));
            let mime = bytes
                .as_deref()
                .and_then(crate::toolkit::image_info)
                .map(|i| i.mime)
                .unwrap_or_default();
            return Ok(FileDownload::Headers(vec![
                ("Content-Type".into(), mime.to_owned()),
                (
                    "Content-Length".into(),
                    bytes.map(|b| b.len()).unwrap_or(0).to_string(),
                ),
            ]));
        }
        Ok(FileDownload::Ignore)
    }

    /// `ConfigHooks::fileDownload()`: the configuration export archive is
    /// not served from the temporary directory in Rupal, so the URI it
    /// answers for is not ported.
    fn config(uri: &str) -> Result<FileDownload, PageError> {
        if StreamWrapperManager::get_scheme(uri) == Some("temporary")
            && StreamWrapperManager::get_target(uri).as_deref() == Some("config.tar.gz")
        {
            return Err(PageError::NotImplemented(
                "temporary://config.tar.gz download (ConfigHooks::fileDownload)".into(),
            ));
        }
        Ok(FileDownload::Ignore)
    }

    /// `ModuleHandler::invokeAll('file_download', [$uri])`, in module order.
    async fn invoke_all(&self, uri: &str) -> Result<FileDownloadResult, PageError> {
        let mut results = Vec::new();
        for module in &self.ctx.modules {
            let r = match module.as_str() {
                "config" => Self::config(uri)?,
                "editor" => self.editor(uri).await?,
                "file" => self.file(uri).await?,
                "image" => Box::pin(self.image(uri)).await?,
                "system" => Self::system(uri),
                _ => FileDownload::Ignore,
            };
            results.push(r);
        }
        Ok(merge(results))
    }
}

/// The merge of `invokeAll()` and `new ResponseHeaderBag($headers)`.
pub fn merge(results: Vec<FileDownload>) -> FileDownloadResult {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut any = false;
    for r in results {
        match r {
            FileDownload::Ignore => {}
            FileDownload::Deny => return FileDownloadResult::Denied,
            FileDownload::Headers(h) => {
                any = true;
                for (name, value) in h {
                    let name = name.to_ascii_lowercase();
                    match headers.iter_mut().find(|(n, _)| *n == name) {
                        Some(existing) => existing.1 = value,
                        None => headers.push((name, value)),
                    }
                }
            }
        }
    }
    if any {
        FileDownloadResult::Headers(headers)
    } else {
        FileDownloadResult::NoHeaders
    }
}

/// `ImageStyleDownloadController::getUriWithoutConvertedExtension()`.
fn uri_without_converted_extension(uri: &str) -> String {
    let Some((scheme, target)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    let (dir, base) = match target.rsplit_once('/') {
        Some((d, b)) => (Some(d), b),
        None => (None, target),
    };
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

/// `hook_file_download()` of the enabled modules for `uri`, as the image
/// module's private derivative delivery asks it.
///
/// # Errors
///
/// A database error, or an unported access case.
pub async fn invoke_file_download(
    ctx: &PageContext,
    request: &ControllerRequest,
    uri: &str,
) -> Result<FileDownloadResult, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let wrappers = Arc::new(StreamWrapperManager::from_settings(
        &request.services.settings,
        ctx.site_root.clone(),
    ));
    let hooks = Hooks {
        ctx,
        snapshot: rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot)),
        conn: &conn,
        account: access_account(ctx, &conn).await?,
        fs: FileSystem::new(wrappers, &request.services.settings),
    };
    hooks.invoke_all(uri).await
}

/// `FileDownloadController::download()`.
async fn download(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let scheme = match request.raw_parameters.get("scheme") {
        Some(v) => text(Some(v)),
        None => "private".to_owned(),
    };
    let target = text(request.query.get("file"));
    let settings = &request.services.settings;
    let wrappers = Arc::new(StreamWrapperManager::from_settings(
        settings,
        ctx.site_root.clone(),
    ));
    let uri = wrappers.normalize_uri(&format!("{scheme}://{target}"));
    let valid = wrappers.is_valid_scheme(&scheme);
    let fs = FileSystem::new(Arc::clone(&wrappers), settings);
    let Some(path) = fs.local_path(&uri).filter(|p| valid && p.is_file()) else {
        return Err(PageError::NotFound);
    };
    let headers = match invoke_file_download(ctx, request, &uri).await? {
        FileDownloadResult::Headers(h) => h,
        FileDownloadResult::Denied | FileDownloadResult::NoHeaders => {
            return Err(PageError::AccessDenied);
        }
    };
    let body = std::fs::read(&path).map_err(db_error)?;
    Ok(binary_file_response(headers, &path, body))
}

/// `new BinaryFileResponse($uri, 200, $headers, FALSE)` as Symfony sends it
/// (`prepare()`): `Content-Length` of the file, a `charset` for `text/*`
/// types, `Last-Modified` from the file, `Accept-Ranges: bytes`, and
/// `Cache-Control: private` unless a hook gave one (the controller's
/// `setPrivate()`; the core schemes are never public).
pub fn binary_file_response(
    mut headers: Vec<(String, String)>,
    path: &std::path::Path,
    body: Vec<u8>,
) -> ControllerResponse {
    let set = |headers: &mut Vec<(String, String)>, name: &str, value: String| match headers
        .iter_mut()
        .find(|(n, _)| n == name)
    {
        Some(existing) => existing.1 = value,
        None => headers.push((name.to_owned(), value)),
    };
    if !headers.iter().any(|(n, _)| n == "cache-control") {
        headers.push(("cache-control".into(), "private".into()));
    }
    if let Some((_, ct)) = headers.iter_mut().find(|(n, _)| n == "content-type")
        && ct.starts_with("text/")
        && !ct.to_ascii_lowercase().contains("charset")
    {
        ct.push_str("; charset=utf-8");
    }
    if !headers.iter().any(|(n, _)| n == "content-type") {
        headers.push(("content-type".into(), "application/octet-stream".into()));
    }
    set(&mut headers, "content-length", body.len().to_string());
    if let Some(modified) = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    {
        set(
            &mut headers,
            "last-modified",
            rupal_page_cache::page_cache::format_http_date(modified.as_secs() as i64),
        );
    }
    set(&mut headers, "accept-ranges", "bytes".into());
    ControllerResponse::Binary {
        status: 200,
        headers,
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_denies_on_any_minus_one_and_lowercases() {
        assert_eq!(merge(vec![]), FileDownloadResult::NoHeaders);
        assert_eq!(
            merge(vec![FileDownload::Ignore, FileDownload::Ignore]),
            FileDownloadResult::NoHeaders
        );
        let h = |v: &[(&str, &str)]| {
            FileDownload::Headers(v.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect())
        };
        assert_eq!(
            merge(vec![
                h(&[("Content-Type", "text/plain")]),
                FileDownload::Deny
            ]),
            FileDownloadResult::Denied
        );
        assert_eq!(
            merge(vec![
                h(&[("Content-Type", "text/plain"), ("Cache-Control", "private")]),
                h(&[("content-type", "image/png")]),
            ]),
            FileDownloadResult::Headers(vec![
                ("content-type".into(), "image/png".into()),
                ("cache-control".into(), "private".into()),
            ])
        );
    }

    #[test]
    fn system_hook_denies_dot_segments() {
        assert_eq!(Hooks::system("private://a/../b"), FileDownload::Deny);
        assert_eq!(Hooks::system("private://a/./b"), FileDownload::Deny);
        assert_eq!(Hooks::system("private://a/b.txt"), FileDownload::Ignore);
    }

    #[test]
    fn converted_extension() {
        assert_eq!(
            uri_without_converted_extension("private://a/b.png.avif"),
            "private://a/b.png"
        );
        assert_eq!(
            uri_without_converted_extension("private://a/b.png"),
            "private://a/b.png"
        );
    }
}
