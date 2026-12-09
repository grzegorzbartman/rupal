//! Rupal's own asset libraries and their aggregation.
//!
//! - A **library** is a list of stylesheets and scripts of one Rupal theme,
//!   named `<theme>/<name>`. Every theme has the library `global`: its
//!   `STYLESHEETS` and `SCRIPTS` (loaded on every page of the theme and of
//!   the themes that extend it); a theme crate declares more in `LIBRARIES`
//!   (`rupal_admin/views-ui`).
//! - The libraries of a page ([`page_libraries()`]): the `global` libraries
//!   of the theme chain (base theme first), then the libraries that the
//!   page's `#attached` Drupal libraries map to ([`crate::library_map`]).
//! - **Aggregation** ([`page_tags()`] with `aggregate`, the
//!   `system.performance` settings `css.preprocess` and `js.preprocess`):
//!   one CSS and one JS file per page, `/rupal/assets/css/<hash>.css?include=
//!   <ids>`. The hash is a hash of the aggregate's bytes, so the URL changes
//!   with the content and the file is cached for a year. The server builds
//!   the aggregate in memory from the `include` list ([`deliver()`]); a URL
//!   with an outdated hash redirects to the current one.
//!
//! Nothing here reads a Drupal file.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use crate::{ThemeDefinition, asset_url, chain, override_dir, theme, theme_file};

/// The URL prefix of aggregates: `/rupal/assets/<css|js>/<hash>.<ext>`.
pub const AGGREGATE_PREFIX: &str = "/rupal/assets/";

/// The library of a theme that its pages always load.
pub const GLOBAL: &str = "global";

/// One Rupal library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Library {
    /// The theme that ships the files.
    pub theme: &'static str,
    /// The name inside the theme (`global`, `views-ui`).
    pub name: &'static str,
    /// Stylesheets (paths below the theme's `files/`), in order.
    pub css: &'static [&'static str],
    /// Scripts (paths below the theme's `files/`), in order, `defer`.
    pub js: &'static [&'static str],
}

impl Library {
    /// `<theme>/<name>`.
    pub fn id(&self) -> String {
        format!("{}/{}", self.theme, self.name)
    }
}

fn global(t: &'static ThemeDefinition) -> Library {
    Library {
        theme: t.name,
        name: GLOBAL,
        css: t.stylesheets,
        js: t.scripts,
    }
}

/// The library `<theme>/<name>`.
pub fn library(id: &str) -> Option<Library> {
    let (theme_name, name) = id.split_once('/')?;
    let t = theme(theme_name)?;
    if name == GLOBAL {
        return Some(global(t));
    }
    t.libraries
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|&(name, css, js)| Library {
            theme: t.name,
            name,
            css,
            js,
        })
}

/// The libraries of a page in the theme `name` with the attached Drupal
/// libraries `attached`: the chain's global libraries (base theme first),
/// then the mapped libraries of themes in the chain, without duplicates.
pub fn page_libraries(name: &str, attached: &[String]) -> Vec<Library> {
    let themes = chain(name);
    let mut out: Vec<Library> = themes.iter().rev().map(|t| global(t)).collect();
    for drupal in attached {
        for id in crate::library_map::rupal_libraries(drupal).unwrap_or_default() {
            let Some(lib) = library(id) else {
                continue;
            };
            if themes.iter().any(|t| t.name == lib.theme) && !out.contains(&lib) {
                out.push(lib);
            }
        }
    }
    out
}

/// CSS or JS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Stylesheets.
    Css,
    /// Scripts.
    Js,
}

impl Kind {
    /// `css` or `js`.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Css => "css",
            Kind::Js => "js",
        }
    }

    /// The `Content-Type` of an aggregate.
    pub fn content_type(self) -> &'static str {
        match self {
            Kind::Css => "text/css; charset=utf-8",
            Kind::Js => "text/javascript; charset=utf-8",
        }
    }

    fn files(self, lib: &Library) -> &'static [&'static str] {
        match self {
            Kind::Css => lib.css,
            Kind::Js => lib.js,
        }
    }
}

/// Built aggregates (or library pieces) by kind and library list.
type AggregateCache = HashMap<(Kind, String), Arc<Vec<u8>>>;

/// The most whole aggregates kept in memory. The `include` list of an
/// aggregate URL is request input: every order and subset of the libraries
/// is a different aggregate (5 libraries: 325 lists per kind, about 130 KB
/// each; every new library multiplies that), so an unbounded cache grew with
/// each list a client asked for (security review 2026-12 follow-up, S-14).
/// Pages use a handful of lists; the others are built from the cached
/// library pieces on each request.
pub const MAX_CACHED_AGGREGATES: usize = 64;

static AGGREGATES: LazyLock<Mutex<AggregateCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The number of whole aggregates in the cache (tests).
#[doc(hidden)]
pub fn cached_aggregates() -> usize {
    AGGREGATES.lock().map(|c| c.len()).unwrap_or(0)
}

/// The processed files of one library: CSS without comments and
/// indentation and with `url()`s made absolute, JS followed by `;`. Cached
/// per library (a fixed set) unless the override directory is set.
fn library_piece(kind: Kind, lib: &Library, cached: bool) -> Arc<Vec<u8>> {
    static PIECES: LazyLock<Mutex<AggregateCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let key = (kind, lib.id());
    if cached
        && let Ok(cache) = PIECES.lock()
        && let Some(hit) = cache.get(&key)
    {
        return Arc::clone(hit);
    }
    let mut out: Vec<u8> = Vec::new();
    if let Some(t) = theme(lib.theme) {
        for path in kind.files(lib) {
            let Some(bytes) = theme_file(override_dir(), t, path) else {
                continue;
            };
            match kind {
                Kind::Css => {
                    let text = String::from_utf8_lossy(&bytes);
                    out.extend_from_slice(minify_css(&text, t.name, path).as_bytes());
                }
                Kind::Js => {
                    out.extend_from_slice(&bytes);
                    out.extend_from_slice(b"\n;\n");
                }
            }
        }
    }
    let out = Arc::new(out);
    if cached && let Ok(mut cache) = PIECES.lock() {
        cache.insert(key, Arc::clone(&out));
    }
    out
}

/// The aggregate of `libraries`: the files in order, CSS without comments
/// and indentation and with `url()`s made absolute, JS joined with `;`.
pub fn aggregate(kind: Kind, libraries: &[Library]) -> Arc<Vec<u8>> {
    let key = (
        kind,
        libraries
            .iter()
            .map(Library::id)
            .collect::<Vec<_>>()
            .join(","),
    );
    // The override directory can change a file at any time: no cache then.
    let cached = override_dir().is_none();
    if cached
        && let Ok(cache) = AGGREGATES.lock()
        && let Some(hit) = cache.get(&key)
    {
        return Arc::clone(hit);
    }
    let mut out: Vec<u8> = Vec::new();
    for lib in libraries {
        out.extend_from_slice(&library_piece(kind, lib, cached));
    }
    let out = Arc::new(out);
    if cached
        && let Ok(mut cache) = AGGREGATES.lock()
        && cache.len() < MAX_CACHED_AGGREGATES
    {
        cache.insert(key, Arc::clone(&out));
    }
    out
}

/// The aggregate's file name: a hash of its bytes.
fn hash_name(kind: Kind, bytes: &[u8]) -> String {
    format!("{:016x}.{}", crate::fnv(bytes), kind.extension())
}

/// The URL of the aggregate of `libraries`.
pub fn aggregate_url(kind: Kind, libraries: &[Library]) -> String {
    let bytes = aggregate(kind, libraries);
    let include: Vec<String> = libraries.iter().map(Library::id).collect();
    format!(
        "{AGGREGATE_PREFIX}{}/{}?include={}",
        kind.extension(),
        hash_name(kind, &bytes),
        include.join(",")
    )
}

/// What the aggregate route answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// The aggregate (its hash matches the URL).
    Aggregate {
        /// The bytes.
        bytes: Arc<Vec<u8>>,
        /// The `Content-Type`.
        content_type: &'static str,
    },
    /// The hash is outdated: the current URL.
    Redirect(String),
    /// Not an aggregate URL, or a library that does not exist.
    NotFound,
}

/// The answer to `/rupal/assets/<rest>?include=<include>`.
pub fn deliver(rest: &str, include: &str) -> Delivery {
    let Some((ext, file)) = rest.split_once('/') else {
        return Delivery::NotFound;
    };
    let kind = match ext {
        "css" => Kind::Css,
        "js" => Kind::Js,
        _ => return Delivery::NotFound,
    };
    if file.contains('/') || !file.ends_with(&format!(".{ext}")) {
        return Delivery::NotFound;
    }
    let mut libraries: Vec<Library> = Vec::new();
    for id in include.split(',') {
        match library(id) {
            Some(lib) if !libraries.contains(&lib) => libraries.push(lib),
            Some(_) => {}
            None => return Delivery::NotFound,
        }
    }
    if libraries.is_empty() {
        return Delivery::NotFound;
    }
    let bytes = aggregate(kind, &libraries);
    if hash_name(kind, &bytes) == file {
        Delivery::Aggregate {
            bytes,
            content_type: kind.content_type(),
        }
    } else {
        Delivery::Redirect(aggregate_url(kind, &libraries))
    }
}

/// The `<link>` and `<script>` tags of a page in the theme `name` with the
/// attached Drupal libraries `attached`; `aggregate_css`/`aggregate_js`
/// load one aggregate instead of the single files. The favicon link comes
/// with the stylesheets, the `async` scripts (BigPipe) with the scripts.
pub fn page_tags(
    name: &str,
    attached: &[String],
    aggregate_css: bool,
    aggregate_js: bool,
) -> (String, String) {
    let libraries = page_libraries(name, attached);
    let urls = |kind: Kind| -> Vec<String> {
        let files = |lib: &Library| -> Vec<String> {
            kind.files(lib)
                .iter()
                .filter_map(|p| asset_url(lib.theme, p))
                .collect()
        };
        let aggregate = match kind {
            Kind::Css => aggregate_css,
            Kind::Js => aggregate_js,
        };
        if aggregate && libraries.iter().any(|l| !kind.files(l).is_empty()) {
            vec![aggregate_url(kind, &libraries)]
        } else {
            libraries.iter().flat_map(files).collect()
        }
    };
    let mut css: String = urls(Kind::Css)
        .iter()
        .map(|u| format!("<link rel=\"stylesheet\" media=\"all\" href=\"{u}\">\n"))
        .collect();
    // The favicon of the nearest theme of the chain that has one.
    if let Some(url) = chain(name)
        .iter()
        .find_map(|t| asset_url(t.name, "images/favicon.svg"))
    {
        css.push_str(&format!(
            "<link rel=\"icon\" href=\"{url}\" type=\"image/svg+xml\">\n"
        ));
    }
    let mut js: String = crate::async_script_urls(name)
        .iter()
        .map(|u| format!("<script src=\"{u}\" async></script>\n"))
        .collect();
    js.extend(
        urls(Kind::Js)
            .iter()
            .map(|u| format!("<script src=\"{u}\" defer></script>\n")),
    );
    (css, js)
}

/// Rupal's CSS minifier: comments removed (outside strings), lines trimmed,
/// empty lines dropped; a relative `url()` becomes the absolute URL of the
/// theme file (with its version query), so the aggregate works from
/// `/rupal/assets/`.
fn minify_css(text: &str, theme_name: &str, path: &str) -> String {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut code = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            code.push(c);
            if c == '\\' && i + 1 < chars.len() {
                code.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            code.push(c);
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                j += 1;
            }
            i = j + 2;
            continue;
        }
        code.push(c);
        i += 1;
    }
    let mut out = String::with_capacity(code.len());
    for line in code.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        out.push_str(&absolute_urls(line, theme_name, dir));
        out.push('\n');
    }
    out
}

/// `url(x)` with a relative `x` => the theme file's URL.
fn absolute_urls<'a>(line: &'a str, theme_name: &str, dir: &str) -> Cow<'a, str> {
    if !line.contains("url(") {
        return Cow::Borrowed(line);
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("url(") {
        out.push_str(&rest[..start + 4]);
        rest = &rest[start + 4..];
        let Some(end) = rest.find(')') else {
            break;
        };
        let raw = rest[..end].trim();
        let q = raw.chars().next().filter(|c| *c == '"' || *c == '\'');
        let target = q.map_or(raw, |q| raw.trim_matches(q));
        let relative = !target.is_empty()
            && !target.starts_with('/')
            && !target.starts_with('#')
            && !target.contains(':');
        if relative {
            let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
            let (file, suffix) = match target.find(['?', '#']) {
                Some(i) => (&target[..i], &target[i..]),
                None => (target, ""),
            };
            for seg in file.split('/') {
                match seg {
                    "." | "" => {}
                    ".." => {
                        parts.pop();
                    }
                    s => parts.push(s),
                }
            }
            let resolved = parts.join("/");
            let url = if suffix.is_empty() {
                asset_url(theme_name, &resolved)
                    .unwrap_or_else(|| format!("{}{theme_name}/{resolved}", crate::ASSET_PREFIX))
            } else {
                format!("{}{theme_name}/{resolved}{suffix}", crate::ASSET_PREFIX)
            };
            let q = q.map(String::from).unwrap_or_default();
            out.push_str(&format!("{q}{url}{q}"));
        } else {
            out.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// S-14: every order of every subset of the libraries is a valid
    /// `include` list; the cache of whole aggregates stays bounded, and an
    /// aggregate past the bound is the same bytes.
    #[test]
    fn the_aggregate_cache_is_bounded_by_request_input() {
        let ids: Vec<String> = crate::themes()
            .iter()
            .flat_map(|t| {
                std::iter::once(format!("{}/{GLOBAL}", t.name)).chain(
                    t.libraries
                        .iter()
                        .map(|(n, _, _)| format!("{}/{n}", t.name)),
                )
            })
            .collect();
        assert!(ids.len() >= 4, "{ids:?}");
        let first = aggregate(Kind::Js, &[library(&ids[0]).unwrap()]);
        // Every order of every subset (4 libraries: 64 lists per kind).
        fn orders<'a>(ids: &'a [String], prefix: &[&'a String], out: &mut Vec<Vec<&'a String>>) {
            for id in ids {
                if !prefix.contains(&id) {
                    let mut list = prefix.to_vec();
                    list.push(id);
                    out.push(list.clone());
                    orders(ids, &list, out);
                }
            }
        }
        let mut lists: Vec<Vec<&String>> = Vec::new();
        orders(&ids[..ids.len().min(5)], &[], &mut lists);
        assert!(
            lists.len() * 2 > MAX_CACHED_AGGREGATES + 8,
            "{}",
            lists.len()
        );
        for list in &lists {
            let include: Vec<&str> = list.iter().map(|s| s.as_str()).collect();
            for kind in ["css", "js"] {
                assert_ne!(
                    deliver(&format!("{kind}/0.{kind}"), &include.join(",")),
                    Delivery::NotFound
                );
            }
        }
        assert!(cached_aggregates() <= MAX_CACHED_AGGREGATES);
        // Built from the pieces past the bound: the same bytes.
        assert_eq!(aggregate(Kind::Js, &[library(&ids[0]).unwrap()]), first);
        let libs: Vec<Library> = lists[lists.len() - 1]
            .iter()
            .map(|id| library(id).unwrap())
            .collect();
        let mut concat = Vec::new();
        for lib in &libs {
            concat.extend_from_slice(&aggregate(Kind::Css, std::slice::from_ref(lib)));
        }
        assert_eq!(*aggregate(Kind::Css, &libs), concat);
    }

    #[test]
    fn global_libraries_of_the_chain_and_mapped_libraries() {
        let ids = |libs: Vec<Library>| libs.iter().map(Library::id).collect::<Vec<_>>();
        assert_eq!(
            ids(page_libraries("rupal_admin", &[])),
            ["rupal_base/global", "rupal_admin/global"]
        );
        let attached = vec![
            crate::library_map::core::DRUPAL_TABLEDRAG.to_owned(),
            "views_ui/admin.styling".to_owned(),
            "views_ui/views_ui.admin".to_owned(),
            "unknown/library".to_owned(),
        ];
        assert_eq!(
            ids(page_libraries("rupal_admin", &attached)),
            [
                "rupal_base/global",
                "rupal_admin/global",
                "rupal_admin/views-ui"
            ]
        );
        // A library of a theme outside the chain is skipped.
        assert_eq!(
            ids(page_libraries("rupal_front", &attached)),
            ["rupal_base/global", "rupal_front/global"]
        );
    }

    #[test]
    fn every_mapped_library_exists() {
        for (drupal, rupal, _) in crate::library_map::MAP {
            for id in *rupal {
                let lib = library(id).unwrap_or_else(|| panic!("{drupal} => {id}: no library"));
                for p in lib.css.iter().chain(lib.js) {
                    assert!(
                        theme(lib.theme).and_then(|t| t.file(p)).is_some(),
                        "{id}: {p} is not embedded"
                    );
                }
            }
        }
        // No duplicate keys.
        let mut names: Vec<&str> = crate::library_map::MAP.iter().map(|(n, _, _)| *n).collect();
        names.sort_unstable();
        let len = names.len();
        names.dedup();
        assert_eq!(names.len(), len);
    }

    #[test]
    fn aggregate_urls_deliver_and_redirect() {
        let libs = page_libraries("rupal_admin", &[]);
        let url = aggregate_url(Kind::Css, &libs);
        assert!(url.starts_with("/rupal/assets/css/"), "{url}");
        let (path, include) = url.split_once("?include=").unwrap();
        assert_eq!(include, "rupal_base/global,rupal_admin/global");
        let rest = path.strip_prefix(AGGREGATE_PREFIX).unwrap();
        let Delivery::Aggregate {
            bytes,
            content_type,
        } = deliver(rest, include)
        else {
            panic!("no aggregate");
        };
        assert_eq!(content_type, "text/css; charset=utf-8");
        let css = String::from_utf8_lossy(&bytes);
        // Comments are gone, the font URL is absolute and versioned.
        assert!(!css.contains("/*"), "comment left");
        assert!(
            css.contains("url(\"/rupal/themes/rupal_base/fonts/InterVariable.woff2?v="),
            "font url not rewritten"
        );
        // The base theme's CSS comes first.
        let base =
            String::from_utf8_lossy(theme("rupal_base").unwrap().file("css/base.css").unwrap())
                .into_owned();
        let first_rule = base
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("/*") && !l.starts_with('*'))
            .unwrap();
        assert!(css.starts_with(first_rule), "{first_rule}");
        assert_eq!(
            deliver("css/0000000000000000.css", include),
            Delivery::Redirect(url.clone())
        );
        assert_eq!(
            deliver("css/x.css", "rupal_base/nothing"),
            Delivery::NotFound
        );
        assert_eq!(deliver("php/x.php", include), Delivery::NotFound);
        // JS: every global script, in order, in one file.
        let js = aggregate(Kind::Js, &libs);
        let js = String::from_utf8_lossy(&js);
        let htmx = js.find("htmx").unwrap();
        let rupal = js.find("Rupal Base: the module loader").unwrap();
        let admin = js.find("Rupal Admin").unwrap();
        assert!(htmx < rupal && rupal < admin);
    }

    #[test]
    fn page_tags_single_files_or_aggregates() {
        let (css, js) = page_tags("rupal_front", &[], false, false);
        assert!(css.contains("/rupal/themes/rupal_base/css/base.css?v="));
        assert!(css.contains("/rupal/themes/rupal_front/css/front.css?v="));
        assert!(css.contains("rel=\"icon\""));
        assert!(js.contains("/rupal/themes/rupal_base/js/bigpipe.js?v=") && js.contains(" async>"));
        assert!(js.contains("/rupal/themes/rupal_base/js/htmx.min.js?v="));
        let (css, js) = page_tags("rupal_front", &[], true, true);
        assert_eq!(css.matches("rel=\"stylesheet\"").count(), 1);
        assert!(css.contains("href=\"/rupal/assets/css/"));
        assert_eq!(js.matches(" defer>").count(), 1);
        assert!(js.contains("src=\"/rupal/assets/js/"));
        // BigPipe's script stays apart (async).
        assert!(js.contains("bigpipe.js"));
    }

    #[test]
    fn css_minifier_keeps_strings_and_rewrites_relative_urls() {
        let css = "/* a */\n  .a { content: \"/* x */\"; }\n\n.b{background:url(../images/favicon.svg)}\n.c{background:url(data:image/svg+xml,x)}\n";
        let out = minify_css(css, "rupal_base", "css/base.css");
        assert!(out.starts_with(".a { content: \"/* x */\"; }\n"), "{out}");
        assert!(
            out.contains("url(/rupal/themes/rupal_base/images/favicon.svg?v="),
            "{out}"
        );
        assert!(out.contains("url(data:image/svg+xml,x)"));
    }
}
