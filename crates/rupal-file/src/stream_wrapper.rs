//! Stream wrappers (`Drupal\Core\StreamWrapper`): a registry of URI schemes.
//!
//! PHP registers PHP stream wrapper classes, so `fopen('public://x')` works
//! everywhere. Rust has no global stream layer: [`StreamWrapperManager`] maps
//! a URI to a local path ([`StreamWrapperManager::realpath`]) and to a URL
//! ([`StreamWrapperManager::external_url`]); [`FileSystem`](crate::FileSystem)
//! does the file operations on the local path.
//!
//! Registered schemes: `public` (always), `temporary` (always), `assets`
//! (always), `private` (only when `file_private_path` is set, like
//! `CoreServiceProvider`). Not ported: `module://`, `theme://`
//! (`ExtensionStreamBase`, read only).

use crate::php;
use rupal_component::url_helper::encode_path;
use rupal_kernel::Settings;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// `StreamWrapperInterface` type bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamWrapperType(pub u32);

impl StreamWrapperType {
    /// `ALL`: every wrapper (filter value).
    pub const ALL: Self = Self(0x0000);
    /// `LOCAL`: a local file system.
    pub const LOCAL: Self = Self(0x0001);
    /// `READ`.
    pub const READ: Self = Self(0x0004);
    /// `WRITE`.
    pub const WRITE: Self = Self(0x0008);
    /// `VISIBLE`: shown in the UI.
    pub const VISIBLE: Self = Self(0x0010);
    /// `HIDDEN`: read and write, not visible.
    pub const HIDDEN: Self = Self(0x000C);
    /// `LOCAL_HIDDEN`.
    pub const LOCAL_HIDDEN: Self = Self(0x000D);
    /// `WRITE_VISIBLE`.
    pub const WRITE_VISIBLE: Self = Self(0x001C);
    /// `READ_VISIBLE`.
    pub const READ_VISIBLE: Self = Self(0x0014);
    /// `NORMAL`.
    pub const NORMAL: Self = Self(0x001C);
    /// `LOCAL_NORMAL`.
    pub const LOCAL_NORMAL: Self = Self(0x001D);

    /// True when all bits of `filter` are set (`($type & $filter) == $filter`).
    pub fn matches(self, filter: Self) -> bool {
        self.0 & filter.0 == filter.0
    }
}

/// The PHP class of a wrapper. It decides the directory and the URL rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamWrapperKind {
    /// `PublicStream`: files served by the web server.
    Public,
    /// `PrivateStream`: files served by Drupal (`/system/files/...`).
    Private,
    /// `TemporaryStream`: temporary files (`/system/temporary?file=...`).
    Temporary,
    /// `AssetsStream`: optimized CSS and JS (a public directory).
    Assets,
}

impl StreamWrapperKind {
    /// `getType()`.
    pub fn wrapper_type(self) -> StreamWrapperType {
        match self {
            Self::Public | Self::Private => StreamWrapperType::LOCAL_NORMAL,
            Self::Temporary | Self::Assets => StreamWrapperType::LOCAL_HIDDEN,
        }
    }

    /// `getName()` (untranslated).
    pub fn name(self) -> &'static str {
        match self {
            Self::Public => "Public files",
            Self::Private => "Private files",
            Self::Temporary => "Temporary files",
            Self::Assets => "Optimized assets files",
        }
    }

    /// `getDescription()` (untranslated).
    pub fn description(self) -> &'static str {
        match self {
            Self::Public => "Public local files served by the webserver.",
            Self::Private => "Private local files served by Drupal.",
            Self::Temporary => "Temporary local files for upload and previews.",
            Self::Assets => "Public local optimized assets files served by the webserver.",
        }
    }
}

/// One registered scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamWrapper {
    /// The scheme, for example `public`.
    pub scheme: String,
    /// The wrapper class.
    pub kind: StreamWrapperKind,
    /// `getDirectoryPath()`: as configured, relative to the Drupal root or
    /// absolute.
    pub directory: String,
}

/// The request values that URLs need (`$GLOBALS['base_url']` and the
/// current request's host and port).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlContext {
    /// `$GLOBALS['base_url']`: scheme, host, port and base path, without a
    /// trailing slash, for example `http://example.com` or `http://example.com/drupal`.
    pub base_url: String,
    /// `base_path()`: `/` or `/drupal/`.
    pub base_path: String,
}

impl UrlContext {
    /// A context from a base URL (`http://example.com/sub`).
    pub fn new(base_url: &str) -> Self {
        let base_url = base_url.trim_end_matches('/').to_owned();
        let after_host = base_url
            .split_once("://")
            .map_or("", |(_, rest)| rest.find('/').map_or("", |i| &rest[i..]));
        let base_path = format!("{}/", after_host.trim_end_matches('/'));
        Self {
            base_url,
            base_path,
        }
    }

    /// `scheme://host[:port]` of the base URL.
    pub fn scheme_and_host(&self) -> &str {
        let after = self.base_url.find("://").map_or(0, |i| i + 3);
        match self.base_url[after..].find('/') {
            Some(i) => &self.base_url[..after + i],
            None => &self.base_url,
        }
    }
}

/// `StreamWrapperManager` (`stream_wrapper_manager`).
#[derive(Debug, Clone)]
pub struct StreamWrapperManager {
    app_root: PathBuf,
    wrappers: Vec<StreamWrapper>,
    public_path: String,
    public_base_url: Option<String>,
    assets_path: Option<String>,
    private_path: Option<String>,
}

static SCHEME: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"^(?:([A-Za-z0-9_\-]+)://|(data):)").ok());

impl StreamWrapperManager {
    /// The core wrappers for `settings`. `app_root` is the Drupal root:
    /// relative directories are relative to it (PHP: the working directory).
    pub fn from_settings(settings: &Settings, app_root: impl Into<PathBuf>) -> Self {
        let public_path = settings.public_files().to_string_lossy().into_owned();
        let assets_path = settings
            .file_assets_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let private_path = settings
            .file_private_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.is_empty());
        let temp = temp_directory(settings);
        let mut m = Self {
            app_root: app_root.into(),
            wrappers: Vec::new(),
            public_path: public_path.clone(),
            public_base_url: settings
                .file_public_base_url
                .clone()
                .filter(|u| !u.is_empty()),
            assets_path: assets_path.clone(),
            private_path: private_path.clone(),
        };
        // Same order as the PHP container (core.services.yml tags).
        m.register(
            "assets",
            StreamWrapperKind::Assets,
            assets_path.unwrap_or_else(|| public_path.clone()),
        );
        m.register("public", StreamWrapperKind::Public, public_path);
        m.register("temporary", StreamWrapperKind::Temporary, temp);
        if let Some(private) = private_path {
            m.register("private", StreamWrapperKind::Private, private);
        }
        m
    }

    /// Registers (or replaces) a local wrapper for `scheme`.
    pub fn register(&mut self, scheme: &str, kind: StreamWrapperKind, directory: String) {
        self.wrappers.retain(|w| w.scheme != scheme);
        self.wrappers.push(StreamWrapper {
            scheme: scheme.to_owned(),
            kind,
            directory,
        });
    }

    /// The Drupal root.
    pub fn app_root(&self) -> &Path {
        &self.app_root
    }

    /// `getWrappers($filter)`: the wrappers whose type has all bits of `filter`.
    pub fn get_wrappers(&self, filter: StreamWrapperType) -> Vec<&StreamWrapper> {
        self.wrappers
            .iter()
            .filter(|w| w.kind.wrapper_type().matches(filter))
            .collect()
    }

    /// `getNames($filter)`.
    pub fn get_names(&self, filter: StreamWrapperType) -> Vec<(&str, &'static str)> {
        self.get_wrappers(filter)
            .into_iter()
            .map(|w| (w.scheme.as_str(), w.kind.name()))
            .collect()
    }

    /// `getViaScheme($scheme)`.
    pub fn get_via_scheme(&self, scheme: &str) -> Option<&StreamWrapper> {
        self.wrappers.iter().find(|w| w.scheme == scheme)
    }

    /// `getViaUri($uri)`.
    pub fn get_via_uri(&self, uri: &str) -> Option<&StreamWrapper> {
        self.get_via_scheme(Self::get_scheme(uri)?)
    }

    /// `StreamWrapperManager::getScheme()`: `public` for `public://x`,
    /// `data` for `data:x`. `None` for paths and invalid schemes.
    pub fn get_scheme(uri: &str) -> Option<&str> {
        let re = SCHEME.as_ref()?;
        let caps = re.captures(uri)?;
        caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str())
    }

    /// `StreamWrapperManager::getTarget()`: the part after `scheme://`
    /// (or `data:`) without leading and trailing slashes. `None` when that
    /// gives the URI unchanged (PHP `FALSE`).
    pub fn get_target(uri: &str) -> Option<String> {
        let rest = match SCHEME.as_ref().and_then(|re| re.find(uri)) {
            Some(m) => &uri[m.end()..],
            None => uri,
        };
        let target = php::trim_chars(rest, &['\\', '/']);
        (target != uri).then(|| target.to_owned())
    }

    /// `isValidScheme()`: the scheme is registered.
    pub fn is_valid_scheme(&self, scheme: &str) -> bool {
        !scheme.is_empty() && self.get_via_scheme(scheme).is_some()
    }

    /// `isValidUri()`.
    pub fn is_valid_uri(&self, uri: &str) -> bool {
        Self::get_scheme(uri).is_some_and(|s| self.is_valid_scheme(s))
    }

    /// `normalizeUri()`: removes `.`, `..` (not above the root: a leading
    /// `..` is kept and stops the normalization) and empty segments of the
    /// target of a registered scheme. Other URIs are returned unchanged.
    /// `$settings['file_sa_core_2023_005_schemes']` is not supported.
    pub fn normalize_uri(&self, uri: &str) -> String {
        let Some(scheme) = Self::get_scheme(uri) else {
            return uri.to_owned();
        };
        if !self.is_valid_scheme(scheme) {
            return uri.to_owned();
        }
        let Some(target) = Self::get_target(uri) else {
            return uri.to_owned();
        };
        // All registered wrappers are local (LocalStream subclasses).
        let parts: Vec<&str> = target.split('/').collect();
        let mut normalized: Vec<&str> = Vec::new();
        let mut i = 0;
        while i < parts.len() {
            let part = parts[i];
            i += 1;
            if part.is_empty() || part == "." {
                continue;
            } else if part == ".." && normalized.is_empty() {
                normalized.push(part);
                break;
            } else if part == ".." {
                normalized.pop();
            } else {
                normalized.push(part);
            }
        }
        normalized.extend_from_slice(&parts[i..]);
        format!("{scheme}://{}", normalized.join("/"))
    }

    /// `LocalStream::dirname()` for a registered scheme.
    pub fn wrapper_dirname(uri: &str) -> String {
        let (scheme, rest) = uri.split_once("://").unwrap_or((uri, ""));
        let target = php::trim_chars(rest, &['\\', '/']);
        let mut dirname = php::dirname(target);
        if dirname == "." {
            dirname.clear();
        }
        format!("{scheme}://{dirname}")
    }

    /// The directory of a wrapper as an absolute path (not resolved).
    pub fn directory_path(&self, wrapper: &StreamWrapper) -> PathBuf {
        self.app_root.join(&wrapper.directory)
    }

    /// `LocalStream::getLocalPath()` (`realpath()` of a URI): the real path,
    /// or for a file that does not exist the real path of its directory plus
    /// the file name. `None` outside the wrapper directory (`..`, symlinks),
    /// for public files inside the private directory, and for unknown schemes.
    pub fn realpath(&self, uri: &str) -> Option<PathBuf> {
        let wrapper = self.get_via_uri(uri)?;
        let (_, rest) = uri.split_once("://")?;
        let target = php::trim_chars(rest, &['\\', '/']);
        let dir = self.directory_path(wrapper);
        let path = format!("{}/{target}", dir.to_string_lossy());
        let real = match std::fs::canonicalize(&path) {
            Ok(p) => p.to_string_lossy().into_owned(),
            Err(_) => {
                let parent = std::fs::canonicalize(php::dirname(&path))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("{parent}/{}", php::basename(&path))
            }
        };
        let directory = std::fs::canonicalize(&dir).ok()?;
        if !real.starts_with(directory.to_string_lossy().as_ref()) {
            return None;
        }
        if wrapper.kind == StreamWrapperKind::Public
            && let Some(private) = &self.private_path
            && let Ok(private) = std::fs::canonicalize(self.app_root.join(private))
            && real.starts_with(private.to_string_lossy().as_ref())
        {
            return None;
        }
        Some(PathBuf::from(real))
    }

    /// The path that `mkdir($uri, ..., recursive: TRUE)` uses
    /// (`getDirectoryPath() . '/' . getTarget()`, no real path check).
    pub fn unchecked_local_path(&self, uri: &str) -> Option<PathBuf> {
        let wrapper = self.get_via_uri(uri)?;
        let (_, rest) = uri.split_once("://")?;
        let target = php::trim_chars(rest, &['\\', '/']);
        Some(PathBuf::from(format!(
            "{}/{target}",
            self.directory_path(wrapper).to_string_lossy()
        )))
    }

    /// `PublicStream::baseUrl()`.
    pub fn public_base_url(&self, ctx: &UrlContext) -> String {
        match &self.public_base_url {
            Some(url) => url.clone(),
            None => format!("{}/{}", ctx.base_url, self.public_path),
        }
    }

    /// `AssetsStream::baseUrl()`.
    pub fn assets_base_url(&self, ctx: &UrlContext) -> String {
        match &self.assets_path {
            Some(path) if *path != self.public_path => format!("{}/{path}", ctx.base_url),
            _ => self.public_base_url(ctx),
        }
    }

    /// `getExternalUrl()` of the wrapper of `uri`. `None` for an unknown scheme.
    pub fn external_url(&self, uri: &str, ctx: &UrlContext) -> Option<String> {
        let wrapper = self.get_via_uri(uri)?;
        Some(external_url_for(self, wrapper.kind, uri, ctx))
    }
}

/// `getExternalUrl()` of a wrapper class. Used also for `private://` URLs
/// when no private directory is configured (PHP `new PrivateStream()`).
pub fn external_url_for(
    manager: &StreamWrapperManager,
    kind: StreamWrapperKind,
    uri: &str,
    ctx: &UrlContext,
) -> String {
    let rest = uri.split_once("://").map_or("", |(_, r)| r);
    let target = php::trim_chars(rest, &['\\', '/']).replace('\\', "/");
    match kind {
        StreamWrapperKind::Public => {
            format!("{}/{}", manager.public_base_url(ctx), encode_path(&target))
        }
        StreamWrapperKind::Assets => {
            format!("{}/{}", manager.assets_base_url(ctx), encode_path(&target))
        }
        // Url::fromRoute('system.private_file_download', ['filepath' => $path], absolute)
        StreamWrapperKind::Private => {
            let path = route_path(&format!("/system/files/{target}"));
            format!("{}{path}", ctx.base_url)
        }
        // Url::fromRoute('system.temporary', [], ['query' => ['file' => $path]])
        StreamWrapperKind::Temporary => {
            format!(
                "{}/system/temporary?file={}",
                ctx.base_url,
                encode_path(&target)
            )
        }
    }
}

/// Drupal `UrlGenerator` path encoding: `rawurlencode()` with `/` kept and
/// `.`/`..` segments encoded.
fn route_path(path: &str) -> String {
    let path = if path.starts_with("//") {
        format!("/{}", path.trim_start_matches('/'))
    } else {
        path.to_owned()
    };
    let encoded = encode_path(&path);
    if !encoded.contains("/.") {
        return encoded;
    }
    encoded
        .split('/')
        .map(|s| match s {
            "." => "%2E",
            ".." => "%2E%2E",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `FileSystem::getTempDirectory()`: `file_temp_path`, else the OS temporary
/// directory.
pub fn temp_directory(settings: &Settings) -> String {
    match &settings.file_temp_path {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => std::env::temp_dir()
            .to_string_lossy()
            .trim_end_matches('/')
            .to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_paths_encode_dot_segments() {
        assert_eq!(
            route_path("/system/files/a/../b"),
            "/system/files/a/%2E%2E/b"
        );
        assert_eq!(route_path("/system/files/a b"), "/system/files/a%20b");
    }

    #[test]
    fn url_context_splits_base_path() {
        let c = UrlContext::new("http://example.com/sub/");
        assert_eq!(c.base_url, "http://example.com/sub");
        assert_eq!(c.base_path, "/sub/");
        assert_eq!(c.scheme_and_host(), "http://example.com");
        assert_eq!(UrlContext::new("http://example.com").base_path, "/");
    }
}
