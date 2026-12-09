//! The web server part: which requests are files, which are denied and which
//! go to Drupal (`index.php`).
//!
//! PHP Drupal needs a web server in front of it. The reference site runs the
//! DDEV nginx configuration for Drupal (`.ddev/nginx_full/nginx-site.conf`,
//! nginx 1.26); Apache sites use `.htaccess` with the same deny list. Rupal
//! serves the files itself and keeps the nginx rules, in nginx order:
//!
//! 1. `location = /favicon.ico`: the file or a server 404 (no Drupal page).
//! 2. `location ^~ /system/files/`: Drupal (no regex locations are checked).
//! 3. Regex locations, first match wins:
//!    - `~* ^/sites/[^/]+/files/.*\.php(/|$)`: 403.
//!    - `~ ^/sites/.*/files/styles/`: the file, else Drupal.
//!    - code and config files (`.yml`, `.twig`, `.module`, `.inc`, `composer.json`, ...): 403.
//!    - dot files except `/.well-known/`: 403.
//!    - backup and log files (`.bak`, `.sql`, `.log`, `~`, ...): 403.
//!    - `[^/]\.php(/|$)` or `^/update.php`: a PHP script. Missing: server 404.
//!      `/index.php` is the Drupal front controller; other scripts
//!      (`update.php`, `core/install.php`, ...) are not ported: 501.
//!    - images, fonts, media, `.js`, `.css`: the file, else Drupal.
//! 4. `location /`: the file; a directory without a trailing slash: 301 to
//!    the slash; a directory: its index file or 403; else Drupal.
//!
//! A document root without `index.php` is a Rupal site root (the
//! files of an imported site, `rupal import:php-site --copy-files`, without
//! the PHP site's code): Rupal is its front controller, so a directory
//! without an index file and `/index.php` go to Rupal instead of the server's
//! 403 and 404.
//!
//! Without the `drupal-themes` feature every site
//! root is a Rupal site root (nothing below it is probed for `index.php`),
//! and the only files served are the public files (`public://`, through the
//! stream wrapper) and the site's own `/favicon.ico` and `/robots.txt`: no
//! other file below the site root is read, so a Drupal docroot passed as the
//! site root gives none of its files.
//!
//! The URI is decoded and normalized first (nginx `$uri`: `%XX` decoded,
//! `//` merged, `.` and `..` resolved; `..` above the root is a 400).
//! Content types come from the nginx `mime.types` of the reference site.

use std::path::{Path, PathBuf};

/// What the web server does with a request path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticDecision {
    /// Serve this file.
    File(PathBuf),
    /// Send the request to Drupal with this path info (raw, not decoded).
    Drupal(String),
    /// 301 to this location (a directory without the trailing slash).
    Redirect(String),
    /// A PHP script that Rupal does not have (`/core/install.php`).
    PhpScript(String),
    /// A server error page with this status (403, 404, 400).
    Deny(u16),
}

/// The web server rules for one document root.
#[derive(Debug, Clone)]
pub struct StaticFiles {
    site_root: PathBuf,
    /// No `index.php` in the document root: Rupal is the front controller.
    rupal_root: bool,
    /// `public://` paths, for files under the public file path.
    wrappers: Option<std::sync::Arc<rupal_file::stream_wrapper::StreamWrapperManager>>,
    public_prefix: Option<String>,
}

/// nginx's pattern for code and config files.
const CODE_FILES: &str = r"\.(?:engine|inc|install|make|module|profile|po|sh|[^/]*sql|theme|twig|tpl(?:\.php)?|xtmpl|yml)(?:~|\.sw[op]|\.bak|\.orig|\.save)?$|/(?:Entries[^/]*|Repository|Root|Tag|Template|composer\.(?:json|lock)|web\.config|yarn\.lock|package\.json)$|/#[^/]*#$|\.php(?:~|\.sw[op]|\.bak|\.orig|\.save)$";
const DOT_FILES: &str = r"(?i)/\.(?!well-known/)";
const BACKUP_FILES: &str = r"(?i)(?:\.(?:bak|conf|dist|fla|in[ci]|log|psd|sh|sql|sw[op])|~)$";
const MEDIA_FILES: &str =
    r"(?i)\.(jpg|jpeg|gif|png|ico|cur|gz|svg|svgz|mp4|ogg|ogv|webm|webp|htc)$";
const ASSET_FILES: &str = r"(?i)\.(js|css)$";
const PHP_FILES: &str = r"[^/]\.php(/|$)|^/update.php";
const FILES_PHP: &str = r"(?i)^/sites/[^/]+/files/.*\.php(/|$)";
const IMAGE_STYLES: &str = r"^/sites/.*/files/styles/";

struct Rules {
    code: fancy_regex::Regex,
    dot: fancy_regex::Regex,
    backup: fancy_regex::Regex,
    media: fancy_regex::Regex,
    asset: fancy_regex::Regex,
    php: fancy_regex::Regex,
    files_php: fancy_regex::Regex,
    styles: fancy_regex::Regex,
}

fn rules() -> Option<&'static Rules> {
    static RULES: std::sync::OnceLock<Option<Rules>> = std::sync::OnceLock::new();
    RULES
        .get_or_init(|| {
            let r = |p: &str| fancy_regex::Regex::new(p).ok();
            Some(Rules {
                code: r(CODE_FILES)?,
                dot: r(DOT_FILES)?,
                backup: r(BACKUP_FILES)?,
                media: r(MEDIA_FILES)?,
                asset: r(ASSET_FILES)?,
                php: r(PHP_FILES)?,
                files_php: r(FILES_PHP)?,
                styles: r(IMAGE_STYLES)?,
            })
        })
        .as_ref()
}

fn is(re: &fancy_regex::Regex, s: &str) -> bool {
    re.is_match(s).unwrap_or(false)
}

impl StaticFiles {
    /// Rules for `site_root`. `settings` gives the public file path
    /// (`file_public_path`): files below it are resolved through the
    /// `public://` stream wrapper (containment checks of `rupal-file`).
    pub fn new(site_root: impl Into<PathBuf>, settings: Option<&rupal_kernel::Settings>) -> Self {
        let site_root = site_root.into();
        let (wrappers, public_prefix) = match settings {
            Some(s) => {
                let prefix = s.public_files_url_path().map(|p| format!("/{p}/"));
                (
                    Some(std::sync::Arc::new(
                        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
                            s,
                            site_root.clone(),
                        ),
                    )),
                    prefix,
                )
            }
            None => (None, None),
        };
        let mut rules = Self {
            site_root,
            wrappers,
            public_prefix,
            rupal_root: false,
        };
        // The front controller check of `php()`, once for the root.
        #[cfg(feature = "drupal-themes")]
        {
            rules.rupal_root = !rules.local("/index.php").is_some_and(|p| p.is_file());
        }
        #[cfg(not(feature = "drupal-themes"))]
        {
            rules.rupal_root = true;
        }
        rules
    }

    /// The document root.
    pub fn site_root(&self) -> &Path {
        &self.site_root
    }

    /// Whether the document root is a Rupal site root (no `index.php`).
    pub fn is_rupal_root(&self) -> bool {
        self.rupal_root
    }

    /// Decides what to do with `raw_path` (the percent-encoded request path,
    /// no query string).
    pub fn decide(&self, raw_path: &str) -> StaticDecision {
        let Some(rules) = rules() else {
            return StaticDecision::Drupal(raw_path.to_owned());
        };
        let Some(uri) = normalize_uri(raw_path) else {
            return StaticDecision::Deny(400);
        };
        if uri == "/favicon.ico" {
            return match self.file(&uri) {
                Some(f) => StaticDecision::File(f),
                None => StaticDecision::Deny(404),
            };
        }
        if uri.starts_with("/system/files/") {
            return self.file_or_drupal(&uri, raw_path);
        }
        if is(&rules.files_php, &uri) {
            return StaticDecision::Deny(403);
        }
        if is(&rules.styles, &uri) {
            return self.file_or_drupal(&uri, raw_path);
        }
        if is(&rules.code, &uri) || is(&rules.dot, &uri) || is(&rules.backup, &uri) {
            return StaticDecision::Deny(403);
        }
        if is(&rules.php, &uri) {
            return self.php(&uri, raw_path);
        }
        if is(&rules.media, &uri) || is(&rules.asset, &uri) {
            return self.file_or_drupal(&uri, raw_path);
        }
        // location / { try_files $uri $uri/ /index.php?$query_string; }
        if let Some(f) = self.file(&uri) {
            return StaticDecision::File(f);
        }
        if let Some(dir) = self.local(&uri).filter(|p| p.is_dir()) {
            if !uri.ends_with('/') {
                return StaticDecision::Redirect(format!("{uri}/"));
            }
            for index in ["index.php", "index.htm", "index.html"] {
                if dir.join(index).is_file() {
                    let target = format!("{uri}{index}");
                    return if index == "index.php" {
                        self.php(&target, raw_path)
                    } else {
                        StaticDecision::File(dir.join(index))
                    };
                }
            }
            if self.rupal_root {
                return StaticDecision::Drupal(raw_path.to_owned());
            }
            return StaticDecision::Deny(403);
        }
        StaticDecision::Drupal(raw_path.to_owned())
    }

    /// `fastcgi_split_path_info ^(.+?\.php)(/.*)$`, then the script must exist.
    fn php(&self, uri: &str, raw_path: &str) -> StaticDecision {
        let script = match uri.find(".php") {
            Some(i) => &uri[..i + 4],
            None => uri,
        };
        let front = script == "/index.php";
        // `update.php` boots `UpdateKernel`, which routes its path
        // (`system.db_update`, `/update.php/{op}`): Rupal's router answers
        // it.
        if script == "/update.php" {
            return StaticDecision::Drupal(raw_path.to_owned());
        }
        if !(front && self.rupal_root) && !self.local(script).is_some_and(|p| p.is_file()) {
            return StaticDecision::Deny(404);
        }
        if front {
            // Drupal's base URL is the script: the path info follows it.
            let rest = raw_path
                .strip_prefix("/index.php")
                .filter(|r| r.is_empty() || r.starts_with('/'))
                .unwrap_or("");
            return StaticDecision::Drupal(if rest.is_empty() {
                "/".to_owned()
            } else {
                rest.to_owned()
            });
        }
        StaticDecision::PhpScript(script.to_owned())
    }

    fn file_or_drupal(&self, uri: &str, raw_path: &str) -> StaticDecision {
        match self.file(uri) {
            Some(f) => StaticDecision::File(f),
            None => StaticDecision::Drupal(raw_path.to_owned()),
        }
    }

    /// The local path of a normalized URI (no check that it exists).
    fn local(&self, uri: &str) -> Option<PathBuf> {
        if let (Some(prefix), Some(wrappers)) = (&self.public_prefix, &self.wrappers)
            && let Some(target) = uri.strip_prefix(prefix.as_str())
        {
            return wrappers.realpath(&format!("public://{target}"));
        }
        // Only the public files and the site's own favicon and robots.txt.
        #[cfg(not(feature = "drupal-themes"))]
        if !matches!(uri, "/favicon.ico" | "/robots.txt") {
            return None;
        }
        Some(self.site_root.join(uri.trim_start_matches('/')))
    }

    /// The regular file for a normalized URI (`try_files $uri`).
    fn file(&self, uri: &str) -> Option<PathBuf> {
        if uri.ends_with('/') {
            return None;
        }
        self.local(uri).filter(|p| p.is_file())
    }
}

/// The URL of `assets://` without a trailing slash
/// (`$settings['file_assets_path']`, default the public files path).
pub(crate) fn assets_url(settings: &rupal_kernel::Settings) -> String {
    let path = settings
        .file_assets_path
        .clone()
        .or_else(|| settings.file_public_path.clone())
        .unwrap_or_else(|| "sites/default/files".into());
    format!("/{}", path.to_string_lossy().trim_matches('/'))
}

/// nginx's URI normalization: percent-decoding, merged slashes, `.` and `..`
/// segments. `None` for `..` above the root or a path that is not UTF-8.
pub fn normalize_uri(raw: &str) -> Option<String> {
    let decoded = rupal_routing::url_decode(raw.as_bytes(), false);
    let decoded = String::from_utf8(decoded).ok()?;
    if decoded.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in decoded.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    let trailing = decoded.ends_with('/') || decoded.ends_with("/.") || decoded.ends_with("/..");
    let mut out = format!("/{}", parts.join("/"));
    if trailing && !parts.is_empty() {
        out.push('/');
    }
    Some(out)
}

/// The content type of a file name (nginx `mime.types`; default
/// `application/octet-stream`).
pub fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    MIME_TYPES
        .iter()
        .find(|(_, exts)| exts.split(' ').any(|e| e == ext))
        .map_or("application/octet-stream", |(t, _)| t)
}

/// nginx 1.26 `mime.types` of the reference site (DDEV web image).
const MIME_TYPES: &[(&str, &str)] = &[
    ("text/html", "html htm shtml"),
    ("text/css", "css"),
    ("text/xml", "xml"),
    ("image/gif", "gif"),
    ("image/jpeg", "jpeg jpg"),
    ("application/atom+xml", "atom"),
    ("application/rss+xml", "rss"),
    ("text/mathml", "mml"),
    ("text/plain", "txt"),
    ("text/vnd.sun.j2me.app-descriptor", "jad"),
    ("text/vnd.wap.wml", "wml"),
    ("text/x-component", "htc"),
    ("image/avif", "avif"),
    ("image/png", "png"),
    ("image/svg+xml", "svg svgz"),
    ("image/tiff", "tif tiff"),
    ("image/vnd.wap.wbmp", "wbmp"),
    ("image/webp", "webp"),
    ("image/x-icon", "ico"),
    ("image/x-jng", "jng"),
    ("image/x-ms-bmp", "bmp"),
    ("font/woff", "woff"),
    ("font/woff2", "woff2"),
    ("application/java-archive", "jar war ear"),
    ("application/json", "json"),
    ("application/mac-binhex40", "hqx"),
    ("application/msword", "doc"),
    ("application/pdf", "pdf"),
    ("application/postscript", "ps eps ai"),
    ("application/rtf", "rtf"),
    ("application/vnd.apple.mpegurl", "m3u8"),
    ("application/vnd.google-earth.kml+xml", "kml"),
    ("application/vnd.google-earth.kmz", "kmz"),
    ("application/vnd.ms-excel", "xls"),
    ("application/vnd.ms-fontobject", "eot"),
    ("application/vnd.ms-powerpoint", "ppt"),
    ("application/vnd.oasis.opendocument.graphics", "odg"),
    ("application/vnd.oasis.opendocument.presentation", "odp"),
    ("application/vnd.oasis.opendocument.spreadsheet", "ods"),
    ("application/vnd.oasis.opendocument.text", "odt"),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
    ),
    ("application/vnd.wap.wmlc", "wmlc"),
    ("application/wasm", "wasm"),
    ("application/x-7z-compressed", "7z"),
    ("application/x-cocoa", "cco"),
    ("application/x-java-archive-diff", "jardiff"),
    ("application/x-java-jnlp-file", "jnlp"),
    ("application/x-makeself", "run"),
    ("application/x-perl", "pl pm"),
    ("application/x-pilot", "prc pdb"),
    ("application/x-rar-compressed", "rar"),
    ("application/x-redhat-package-manager", "rpm"),
    ("application/x-sea", "sea"),
    ("application/x-shockwave-flash", "swf"),
    ("application/x-stuffit", "sit"),
    ("application/x-tcl", "tcl tk"),
    ("application/x-x509-ca-cert", "der pem crt"),
    ("application/x-xpinstall", "xpi"),
    ("application/xhtml+xml", "xhtml"),
    ("application/xspf+xml", "xspf"),
    ("application/zip", "zip"),
    (
        "application/octet-stream",
        "bin exe dll deb dmg iso img msi msp msm",
    ),
    ("audio/midi", "mid midi kar"),
    ("audio/mpeg", "mp3"),
    ("audio/ogg", "ogg"),
    ("audio/x-m4a", "m4a"),
    ("audio/x-realaudio", "ra"),
    ("video/3gpp", "3gpp 3gp"),
    ("video/mp2t", "ts"),
    ("video/mp4", "mp4"),
    ("video/mpeg", "mpeg mpg"),
    ("video/quicktime", "mov"),
    ("video/webm", "webm"),
    ("video/x-flv", "flv"),
    ("video/x-m4v", "m4v"),
    ("video/x-mng", "mng"),
    ("video/x-ms-asf", "asx asf"),
    ("video/x-ms-wmv", "wmv"),
    ("video/x-msvideo", "avi"),
    ("text/javascript", "js cjs mjs"),
    ("application/xslt+xml", "xsl xslt"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_like_nginx() {
        assert_eq!(normalize_uri("/a//b/./c/../d").as_deref(), Some("/a/b/d"));
        assert_eq!(normalize_uri("/core/").as_deref(), Some("/core/"));
        assert_eq!(normalize_uri("/a%20b.js").as_deref(), Some("/a b.js"));
        assert_eq!(normalize_uri("/%2e%2e/etc/passwd"), None);
        assert_eq!(normalize_uri("/../x"), None);
        assert_eq!(normalize_uri("/").as_deref(), Some("/"));
    }

    #[test]
    fn content_types_like_nginx() {
        assert_eq!(content_type(Path::new("a.js")), "text/javascript");
        assert_eq!(content_type(Path::new("a.CSS")), "text/css");
        assert_eq!(content_type(Path::new("a.svg")), "image/svg+xml");
        assert_eq!(
            content_type(Path::new("README.md")),
            "application/octet-stream"
        );
        assert_eq!(content_type(Path::new("robots.txt")), "text/plain");
    }

    /// Without the `drupal-themes` feature only the
    /// public files and the site's own favicon and robots.txt are served:
    /// a Drupal file below the site root is never read, and nothing is
    /// probed for `index.php`.
    #[test]
    #[cfg(not(feature = "drupal-themes"))]
    fn default_build_serves_only_site_files() {
        // The canonical temporary directory: the rules answer with resolved
        // paths, and on macOS `/var` is a symbolic link to `/private/var`.
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("rupal-site-files-{}", std::process::id()));
        let files = dir.join("sites/s/files");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::create_dir_all(dir.join("core/misc")).unwrap();
        std::fs::write(files.join("a.png"), b"png").unwrap();
        std::fs::write(dir.join("core/misc/druplicon.png"), b"png").unwrap();
        std::fs::write(dir.join("robots.txt"), b"User-agent: *").unwrap();
        std::fs::write(dir.join("index.php"), b"<?php").unwrap();
        let settings = rupal_kernel::Settings {
            file_public_path: Some("sites/s/files".into()),
            ..rupal_kernel::Settings::default()
        };
        let rules = StaticFiles::new(&dir, Some(&settings));
        assert!(rules.is_rupal_root());
        if rules_available() {
            assert_eq!(
                rules.decide("/sites/s/files/a.png"),
                StaticDecision::File(files.join("a.png"))
            );
            assert_eq!(
                rules.decide("/robots.txt"),
                StaticDecision::File(dir.join("robots.txt"))
            );
            assert_eq!(
                rules.decide("/core/misc/druplicon.png"),
                StaticDecision::Drupal("/core/misc/druplicon.png".into())
            );
            assert_eq!(
                rules.decide("/index.php/node/1"),
                StaticDecision::Drupal("/node/1".into())
            );
            assert_eq!(rules.decide("/core/install.php"), StaticDecision::Deny(404));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A site root without `index.php` (the copied files of an imported
    /// site): its files are served, Rupal answers the rest.
    #[test]
    #[cfg(feature = "drupal-themes")]
    fn rupal_site_root() {
        let dir = std::env::temp_dir().join(format!("rupal-site-root-{}", std::process::id()));
        let files = dir.join("sites/s/files");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(files.join("a.png"), b"png").unwrap();
        let rules = StaticFiles::new(&dir, None);
        if rules_available() {
            assert_eq!(rules.decide("/"), StaticDecision::Drupal("/".into()));
            assert_eq!(
                rules.decide("/index.php/node/1"),
                StaticDecision::Drupal("/node/1".into())
            );
            assert_eq!(
                rules.decide("/sites/s/files/"),
                StaticDecision::Drupal("/sites/s/files/".into())
            );
            assert_eq!(
                rules.decide("/sites/s/files/a.png"),
                StaticDecision::File(files.join("a.png"))
            );
            assert_eq!(
                rules.decide("/core/misc/druplicon.png"),
                StaticDecision::Drupal("/core/misc/druplicon.png".into())
            );
            // With the PHP site's front controller, a directory is the server's 403.
            std::fs::write(dir.join("index.php"), b"<?php").unwrap();
            let php = StaticFiles::new(&dir, None);
            assert_eq!(php.decide("/sites/s/files/"), StaticDecision::Deny(403));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rules_available() -> bool {
        rules().is_some()
    }
}
