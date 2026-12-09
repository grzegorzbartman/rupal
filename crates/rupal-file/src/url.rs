//! `Drupal\Core\File\FileUrlGenerator` (`file_url_generator`): string URLs
//! of URIs and paths. `hook_file_url_alter()` is not invoked yet (no hook
//! is declared for it).

use crate::error::{FileError, Result};
use crate::stream_wrapper::{StreamWrapperManager, UrlContext};
use rupal_component::url_helper::{self, encode_path};

/// `FileUrlGenerator` for one request.
#[derive(Debug, Clone)]
pub struct FileUrlGenerator<'a> {
    wrappers: &'a StreamWrapperManager,
    ctx: &'a UrlContext,
}

impl<'a> FileUrlGenerator<'a> {
    /// A generator for the request of `ctx`.
    pub fn new(wrappers: &'a StreamWrapperManager, ctx: &'a UrlContext) -> Self {
        Self { wrappers, ctx }
    }

    /// `generateString()`: a root-relative URL where possible.
    pub fn generate_string(&self, uri: &str) -> Result<String> {
        self.generate(uri, true)
    }

    /// `generateAbsoluteString()`.
    pub fn generate_absolute_string(&self, uri: &str) -> Result<String> {
        self.generate(uri, false)
    }

    fn generate(&self, uri: &str, relative: bool) -> Result<String> {
        match StreamWrapperManager::get_scheme(uri) {
            None => {
                let base = if relative {
                    self.ctx.base_path.clone()
                } else {
                    format!("{}{}", self.ctx.scheme_and_host(), self.ctx.base_path)
                };
                Ok(generate_path(&base, uri))
            }
            Some("http" | "https" | "data") => Ok(if relative {
                self.transform_relative(uri)
            } else {
                uri.to_owned()
            }),
            Some(_) => {
                let external = self
                    .wrappers
                    .external_url(uri, self.ctx)
                    .ok_or_else(|| FileError::InvalidStreamWrapper(String::new()))?;
                Ok(if relative {
                    self.transform_relative(&external)
                } else {
                    external
                })
            }
        }
    }

    /// `transformRelative($file_url, TRUE)`: removes `scheme://host[:port]`
    /// of the current request.
    pub fn transform_relative(&self, file_url: &str) -> String {
        let host_part = self.ctx.scheme_and_host();
        let (req_scheme, authority) = host_part.split_once("://").unwrap_or(("http", host_part));
        let (host, req_port) = split_port(authority);
        let port = req_port.unwrap_or(if req_scheme == "https" { 443 } else { 80 });
        let file_port = url_port(file_url).unwrap_or(port);
        if file_port != port {
            return file_url.to_owned();
        }
        for scheme in ["http://", "https://"] {
            let Some(rest) = file_url.strip_prefix(scheme) else {
                continue;
            };
            let Some(rest) = rest.strip_prefix(host) else {
                continue;
            };
            let rest = match rest.strip_prefix(&format!(":{port}")) {
                Some(r) => r,
                None => rest,
            };
            if rest.is_empty() {
                return "/".to_owned();
            }
            if let Some(r) = rest.strip_prefix('/') {
                return format!("/{r}");
            }
        }
        file_url.to_owned()
    }
}

fn split_port(authority: &str) -> (&str, Option<u16>) {
    match authority.rsplit_once(':') {
        Some((h, p)) => match p.parse() {
            Ok(n) => (h, Some(n)),
            Err(_) => (authority, None),
        },
        None => (authority, None),
    }
}

/// `parse_url($url, PHP_URL_PORT)` for `scheme://host:port/...` URLs.
fn url_port(url: &str) -> Option<u16> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
    split_port(authority).1
}

/// `generatePath()`: a path (not a URI) under `base_url`.
fn generate_path(base_url: &str, uri: &str) -> String {
    if uri.starts_with('/') {
        return uri.to_owned();
    }
    let parsed = url_helper::parse(uri);
    let mut path = format!(
        "{base_url}{}",
        encode_path(parsed.path.as_deref().unwrap_or_default())
    );
    if !parsed.query.is_empty() {
        path.push('?');
        path.push_str(&url_helper::build_query(&parsed.query));
    }
    if !parsed.fragment.is_empty() {
        path.push('#');
        path.push_str(&parsed.fragment);
    }
    path
}

/// `FileUrlGenerator::generate($uri)` of a `public://` URI for a link (the
/// image formatters' `image_link: file`): the `base:` URI of the file's
/// path below the site's base path (`base:sites/default/files/a%20b.jpg`).
/// The path is already encoded (PHP keeps it decoded and encodes it when
/// the URL is rendered: the same bytes). The public path comes from the
/// request's settings (`Settings::public_files_url_path()`; outside a
/// request the default `sites/default/files`). `None` for other schemes
/// and for an absolute public path without a base URL (files not served).
#[must_use]
pub fn public_base_uri(uri: &str) -> Option<String> {
    let target = uri.strip_prefix("public://")?;
    let public = rupal_kernel::RequestContext::with(|c| c.settings.public_files_url_path())
        .unwrap_or_else(|| Some("sites/default/files".to_owned()))?;
    Some(format!("base:{public}/{}", encode_path(target)))
}

#[cfg(test)]
mod public_base_uri_tests {
    use super::public_base_uri;

    #[test]
    fn public_files_only() {
        assert_eq!(
            public_base_uri("public://2026-12/a b.jpg").as_deref(),
            Some("base:sites/default/files/2026-12/a%20b.jpg")
        );
        assert_eq!(public_base_uri("private://a.jpg"), None);
    }
}
