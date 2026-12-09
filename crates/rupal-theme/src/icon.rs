//! The Icon API: icon packs from `<extension>.icons.yml`
//! (`IconPackManager`), the extractors `path`, `svg` and `svg_sprite`
//! (`IconFinder`, `SvgExtractor::extractSvg()`), and the `icon` render
//! element (`Icon::preRenderIcon()`). The `icon()` Twig function is
//! rupal-twig's (`IconsTwigExtension`).
//!
//! Not ported: the JSON schema validation of pack definitions, extractor
//! settings forms, `hook_icon_pack_alter()`, the `icon_info` cache collector
//! (icons are cached in memory per pack).

use std::collections::HashMap;
#[cfg(feature = "drupal-themes")]
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use indexmap::IndexMap;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::markup_value;
use rupal_render::{Element, RenderError};

use crate::values::attribute_value;

/// One icon pack definition (`processDefinition()`): the YAML data plus `id`,
/// `provider`, and the provider path.
#[derive(Debug, Clone)]
pub struct IconPack {
    /// The pack ID.
    pub id: String,
    /// The provider path, relative to the Drupal root.
    pub relative_path: String,
    /// The definition (YAML keys, then `id`, `provider`).
    pub definition: PhpArray,
}

impl IconPack {
    fn extractor(&self) -> String {
        str_of(self.definition.get("extractor")).unwrap_or_default()
    }

    fn sources(&self) -> Vec<String> {
        match self.definition.get("config") {
            Some(Value::Array(c)) => match c.get("sources") {
                Some(Value::Array(s)) => s.iter().filter_map(|(_, v)| str_of(Some(v))).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

fn str_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

/// An icon found by an extractor (`discoverIcons()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconData {
    /// The file (or URL) the icon comes from.
    pub absolute_path: String,
    /// `source`: the file URL or the URL.
    pub source: String,
    /// The `{group}` part of the path.
    pub group: Option<String>,
}

/// A loaded icon (`IconDefinition`).
#[derive(Debug, Clone)]
pub struct IconDefinition {
    /// The icon ID.
    pub icon_id: String,
    /// The pack template.
    pub template: String,
    /// The source (`None` or empty: not in the context).
    pub source: Option<String>,
    /// `getAllData()`: the extractor data, then the definition without
    /// `enabled`, `template`, `description`, `links`, `config`, the paths.
    pub data: PhpArray,
}

/// `IconPackManager` for the enabled modules and installed themes.
///
/// The icon files of a declared pack are files of the Drupal root: only with
/// the `drupal-themes` feature ([`IconPackManager::discover`]) are local
/// icon files found; [`IconPackManager::declared`] knows the packs and their
/// remote sources.
#[derive(Debug, Default)]
pub struct IconPackManager {
    #[cfg(feature = "drupal-themes")]
    root: PathBuf,
    packs: IndexMap<String, IconPack>,
    icons: Mutex<HashMap<String, IndexMap<String, IconData>>>,
}

#[cfg(feature = "drupal-themes")]
const ALLOWED_EXTENSIONS: [&str; 3] = ["svg", "png", "gif"];

impl IconPackManager {
    /// [`Self::declared`] with the local icon files below the Drupal root
    /// `root` (the legacy Drupal-theme path).
    #[cfg(feature = "drupal-themes")]
    pub fn discover(
        root: &Path,
        modules: &[(String, String)],
        themes: &[(String, String)],
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            ..Self::declared(modules, themes)
        }
    }

    /// The declared icon packs of each extension (modules first, in order, then themes). Disabled packs and invalid pack
    /// IDs are skipped.
    pub fn declared(modules: &[(String, String)], themes: &[(String, String)]) -> Self {
        let mut packs = IndexMap::new();
        for (name, path) in modules.iter().chain(themes) {
            let declared = rupal_extension::find(name).map_or(&[][..], |e| e.icon_packs);
            for d in declared {
                let id = d.id.to_owned();
                let def = d.to_array();
                if id.is_empty()
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                {
                    continue;
                }
                if matches!(def.get("enabled"), Some(Value::Bool(false))) {
                    continue;
                }
                let mut definition = def.clone();
                if definition.get("id").is_none() {
                    definition.insert("id", Value::str(&id));
                }
                if definition.get("provider").is_none() {
                    definition.insert("provider", Value::str(name));
                }
                packs.insert(
                    id.clone(),
                    IconPack {
                        id,
                        relative_path: path.clone(),
                        definition,
                    },
                );
            }
        }
        Self {
            packs,
            ..Self::default()
        }
    }

    /// Adds a pack (tests: the packs of a module that is not enabled).
    pub fn add_pack(&mut self, id: &str, relative_path: &str, definition: PhpArray) {
        self.packs.insert(
            id.to_owned(),
            IconPack {
                id: id.to_owned(),
                relative_path: relative_path.to_owned(),
                definition,
            },
        );
    }

    /// The packs.
    pub fn packs(&self) -> impl Iterator<Item = &IconPack> {
        self.packs.values()
    }

    /// `discoverIcons()` of a pack: icon ID => data (cached).
    pub fn icons(&self, pack_id: &str) -> IndexMap<String, IconData> {
        let mut cache = self.icons.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(icons) = cache.get(pack_id) {
            return icons.clone();
        }
        let icons = self
            .packs
            .get(pack_id)
            .map(|p| self.discover_icons(p))
            .unwrap_or_default();
        cache.insert(pack_id.to_owned(), icons.clone());
        icons
    }

    fn discover_icons(&self, pack: &IconPack) -> IndexMap<String, IconData> {
        let extractor = pack.extractor();
        let mut sources = pack.sources();
        if extractor == "svg" {
            // Remote sources are not allowed for the svg extractor.
            sources.retain(|s| url_scheme(s).is_none());
        }
        let files = match extractor.as_str() {
            "path" | "svg" | "svg_sprite" => self.files_from_sources(&sources, &pack.relative_path),
            _ => return IndexMap::new(),
        };
        let mut icons = IndexMap::new();
        for (icon_id, data) in files {
            if extractor == "svg_sprite" {
                for id in sprite_ids(&data.absolute_path) {
                    icons.insert(id, data.clone());
                }
            } else {
                if extractor == "svg" && data.absolute_path.is_empty() {
                    continue;
                }
                icons.insert(icon_id, data);
            }
        }
        icons
    }

    /// `IconFinder::getFilesFromSources()`.
    fn files_from_sources(
        &self,
        sources: &[String],
        relative_path: &str,
    ) -> IndexMap<String, IconData> {
        let mut result = IndexMap::new();
        for source in sources {
            if let Some(scheme) = url_scheme(source) {
                if ![
                    "http", "https", "ftp", "sftp", "webcal", "irc", "news", "nntp", "rtsp", "ssh",
                    "svn", "tel", "telnet", "mailto", "feed",
                ]
                .contains(&scheme.as_str())
                {
                    continue;
                }
                let path = source
                    .split_once("://")
                    .map(|(_, r)| r.split_once('/').map_or("", |(_, p)| p))
                    .unwrap_or_default();
                let path = path.split(['?', '#']).next().unwrap_or_default();
                let file = path.rsplit('/').next().unwrap_or_default();
                let id = file.rsplit_once('.').map_or(file, |(n, _)| n).to_owned();
                result.insert(
                    id,
                    IconData {
                        absolute_path: source.clone(),
                        source: source.clone(),
                        group: None,
                    },
                );
                continue;
            }
            for (k, v) in self.files_from_path(source, relative_path) {
                result.insert(k, v);
            }
        }
        result
    }

    /// `IconFinder::getFilesFromPath()`: no local icon files without the
    /// Drupal root.
    #[cfg(not(feature = "drupal-themes"))]
    #[allow(clippy::unused_self)]
    fn files_from_path(&self, source: &str, relative_path: &str) -> IndexMap<String, IconData> {
        let _ = (source, relative_path);
        IndexMap::new()
    }

    /// `IconFinder::getFilesFromPath()`.
    #[cfg(feature = "drupal-themes")]
    fn files_from_path(&self, source: &str, relative_path: &str) -> IndexMap<String, IconData> {
        let (dirname, basename) = match source.rsplit_once('/') {
            Some((d, b)) => (if d.is_empty() { "/" } else { d }, b),
            None => (".", source),
        };
        let (filename, extension) = match basename.rsplit_once('.') {
            Some((f, e)) => (f, e),
            None => (basename, ""),
        };
        if !extension.is_empty() && extension != "*" && !ALLOWED_EXTENSIONS.contains(&extension) {
            return IndexMap::new();
        }
        let extensions: Vec<&str> = if extension.is_empty() || extension == "*" {
            ALLOWED_EXTENSIONS.to_vec()
        } else {
            vec![extension]
        };
        let filename_wildcard = if filename.is_empty() {
            "*".to_owned()
        } else {
            filename.replace("{icon_id}", "*")
        };
        let dirname = if dirname == "." { "" } else { dirname };
        let root = self.root.to_string_lossy().trim_end_matches('/').to_owned();
        let path = if source.starts_with('/') {
            format!("{root}{dirname}")
        } else {
            format!("{root}/{relative_path}/{dirname}")
        };
        let group_position = path
            .trim_matches('/')
            .split('/')
            .position(|p| p == "{group}")
            .filter(|p| *p > 0);
        let dirs = glob_dirs(&path.replace("{group}", "*"));
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.filter_map(Result::ok) {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                let Some((stem, ext)) = name.rsplit_once('.') else {
                    continue;
                };
                if extensions.contains(&ext) && wildcard_match(&filename_wildcard, stem) {
                    found.push((ext.to_owned(), p));
                }
            }
        }
        // Finder::sortByExtension() (a stable sort in PHP 8).
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let pattern = filename.replace('*', "");
        let has_icon_pattern = pattern.contains("{icon_id}");
        let mut result = IndexMap::new();
        for (_, file) in found {
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let icon_id = if has_icon_pattern {
                icon_id_from_filename(&stem, &pattern)
            } else {
                stem
            };
            let absolute = file.to_string_lossy().into_owned();
            let rel = absolute.strip_prefix(&root).unwrap_or(&absolute).to_owned();
            let group = group_position.and_then(|pos| {
                let dir = file.parent()?.to_string_lossy().into_owned();
                dir.trim_matches('/').split('/').nth(pos).map(str::to_owned)
            });
            result.insert(
                icon_id.clone(),
                IconData {
                    absolute_path: absolute,
                    // FileUrlGenerator::generateString() of a root-relative path.
                    source: rel,
                    group,
                },
            );
        }
        result
    }

    /// `getIcon("pack:icon")`: the loaded icon, or `None`.
    pub fn get_icon(&self, pack_id: &str, icon_id: &str) -> Option<IconDefinition> {
        let pack = self.packs.get(pack_id)?;
        let data = self.icons(pack_id).get(icon_id)?.clone();
        let template = str_of(pack.definition.get("template"))?;
        let mut definition = pack.definition.clone();
        for k in [
            "enabled",
            "template",
            "description",
            "links",
            "config",
            "relative_path",
            "absolute_path",
            "icons",
        ] {
            definition.remove(k);
        }
        let mut all = PhpArray::new();
        if pack.extractor() == "svg" {
            let (content, attributes) = extract_svg(&data.absolute_path)?;
            all.insert("content", markup_value(&content));
            all.insert("attributes", attribute_value(attributes));
        }
        for (k, v) in definition.iter() {
            all.insert(k.clone(), v.clone());
        }
        Some(IconDefinition {
            icon_id: icon_id.to_owned(),
            template,
            source: Some(data.source).filter(|s| !s.is_empty()),
            data: all,
        })
    }

    /// `Icon::preRenderIcon()`: an `inline-template` child with the pack
    /// template; the element is unchanged when the icon does not exist.
    ///
    /// # Errors
    ///
    /// None in practice (the child element is built from a PHP array).
    pub fn pre_render_icon(&self, mut el: Element) -> Result<Element, RenderError> {
        let pack_id = el
            .props
            .get("#pack_id")
            .and_then(|v| str_of(Some(v)))
            .unwrap_or_default();
        let icon_id = el
            .props
            .get("#icon_id")
            .and_then(|v| str_of(Some(v)))
            .unwrap_or_default();
        let Some(icon) = self.get_icon(&pack_id, &icon_id) else {
            return Ok(el);
        };
        let settings = match el.props.get("#settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut context = icon.data.clone();
        if context.get("attributes").is_none() {
            context.insert("attributes", attribute_value(PhpArray::new()));
        }
        for (k, v) in settings.iter() {
            context.insert(k.clone(), v.clone());
        }
        context.insert("icon_id", Value::str(&icon.icon_id));
        if let Some(source) = &icon.source {
            context.insert("source", Value::str(source));
        }
        let mut inline = PhpArray::new();
        inline.insert("#type", Value::str("inline_template"));
        inline.insert("#template", Value::str(&icon.template));
        inline.insert("#context", Value::Array(context));
        if let Some(library) = str_of(icon.data.get("library")) {
            let mut libs = PhpArray::new();
            libs.push(Value::str(&library));
            let mut attached = PhpArray::new();
            attached.insert("library", Value::Array(libs));
            inline.insert("#attached", Value::Array(attached));
        }
        el.set_child("inline-template", Element::from_php(&inline)?);
        Ok(el)
    }
}

fn url_scheme(s: &str) -> Option<String> {
    let (scheme, _) = s.split_once("://")?;
    (!scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
    .then(|| scheme.to_ascii_lowercase())
}

/// `extractIconIdFromFilename()`: the part of the file name in place of
/// `{icon_id}`.
#[cfg(feature = "drupal-themes")]
fn icon_id_from_filename(stem: &str, pattern: &str) -> String {
    let Some((prefix, suffix)) = pattern.split_once("{icon_id}") else {
        return stem.to_owned();
    };
    match stem.find(prefix) {
        Some(start) => {
            let rest = &stem[start + prefix.len()..];
            match rest.rfind(suffix) {
                Some(end) if end > 0 && !suffix.is_empty() => rest[..end].to_owned(),
                _ if suffix.is_empty() && !rest.is_empty() => rest.to_owned(),
                _ => stem.to_owned(),
            }
        }
        None => stem.to_owned(),
    }
}

/// Shell wildcard match with `*` (no `/` in names).
#[cfg(feature = "drupal-themes")]
fn wildcard_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// The directories that match an absolute path with `*` segments
/// (`glob($dir, GLOB_ONLYDIR)`).
#[cfg(feature = "drupal-themes")]
fn glob_dirs(path: &str) -> Vec<PathBuf> {
    let mut current = vec![PathBuf::from("/")];
    for seg in path
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
    {
        let mut next = Vec::new();
        for base in &current {
            if seg.contains('*') {
                let Ok(entries) = std::fs::read_dir(base) else {
                    continue;
                };
                for e in entries.filter_map(Result::ok) {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if e.path().is_dir() && wildcard_match(seg, &name) {
                        next.push(base.join(name));
                    }
                }
            } else {
                let p = base.join(seg);
                if p.is_dir() {
                    next.push(p);
                }
            }
        }
        current = next;
    }
    current
}

/// The `<symbol id>`s of an SVG sprite (root children, else `<defs>`
/// children), only IDs of `[\w-]`.
fn sprite_ids(path: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Some(root) = xml::parse(&text) else {
        return Vec::new();
    };
    let ids = |parent: &xml::Node| -> Vec<String> {
        parent
            .children
            .iter()
            .filter(|c| c.name == "symbol")
            .filter_map(|c| c.attr("id"))
            .filter(|id| {
                !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            })
            .collect()
    };
    let direct = ids(&root);
    if !direct.is_empty() {
        return direct;
    }
    root.children
        .iter()
        .find(|c| c.name == "defs")
        .map(ids)
        .unwrap_or_default()
}

/// `SvgExtractor::extractSvg()`: the children of the root element (`asXML()`
/// of each) and the root attributes without a namespace; `None` when the
/// file is missing, not XML or has no child elements.
pub fn extract_svg(path: &str) -> Option<(String, PhpArray)> {
    if url_scheme(path).is_some() {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let root = xml::parse(&text)?;
    let content: String = root.children.iter().map(|c| c.xml.clone()).collect();
    if content.is_empty() {
        return None;
    }
    let mut attributes = PhpArray::new();
    for (name, value) in &root.attributes {
        if name.contains(':') || name == "xmlns" {
            continue;
        }
        attributes.insert(name.as_str(), Value::str(value));
    }
    Some((content, attributes))
}

/// A small XML reader for icon files: the root element, its attributes and
/// its child elements serialized like libxml's `asXML()`.
mod xml {
    /// An element.
    #[derive(Debug, Default)]
    pub(super) struct Node {
        pub name: String,
        pub attributes: Vec<(String, String)>,
        pub children: Vec<Node>,
        /// `asXML()` of the element.
        pub xml: String,
    }

    impl Node {
        pub fn attr(&self, name: &str) -> Option<String> {
            self.attributes
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        }
    }

    fn decode(s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('&') {
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            let Some(end) = after.find(';') else {
                out.push_str(&rest[i..]);
                return out;
            };
            let ent = &after[..end];
            let ch = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => ent
                    .strip_prefix("#x")
                    .or_else(|| ent.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            match ch {
                Some(c) => out.push(c),
                None => {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn escape(s: &str, attr: bool, ascii: bool) -> String {
        let mut out = String::new();
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' if attr => out.push_str("&quot;"),
                '\n' if attr => out.push_str("&#10;"),
                '\t' if attr => out.push_str("&#9;"),
                '\r' => out.push_str("&#13;"),
                c if ascii && !c.is_ascii() => out.push_str(&format!("&#x{:X};", c as u32)),
                c => out.push(c),
            }
        }
        out
    }

    struct Reader<'a> {
        s: &'a str,
        pos: usize,
        ascii: bool,
    }

    impl Reader<'_> {
        fn rest(&self) -> &str {
            &self.s[self.pos..]
        }

        fn skip_misc(&mut self) -> Option<String> {
            // Comments, PIs, CDATA, doctype: returned verbatim (for content).
            let r = self.rest();
            let (end_pat, start_len) = if r.starts_with("<!--") {
                ("-->", 4)
            } else if r.starts_with("<![CDATA[") {
                ("]]>", 9)
            } else if r.starts_with("<?") {
                ("?>", 2)
            } else if r.starts_with("<!") {
                (">", 2)
            } else {
                return None;
            };
            let end = r[start_len..].find(end_pat)? + start_len + end_pat.len();
            let raw = r[..end].to_owned();
            self.pos += end;
            Some(raw)
        }

        /// Parses an element at `<name`.
        fn element(&mut self) -> Option<Node> {
            let r = self.rest();
            let head_end = tag_end(r)?;
            let head = &r[1..head_end];
            let self_closing = head.ends_with('/');
            let head = head.trim_end_matches('/');
            let name_end = head.find(|c: char| c.is_whitespace()).unwrap_or(head.len());
            let name = head[..name_end].to_owned();
            let attributes = attributes(&head[name_end..]);
            self.pos += head_end + 1;
            let mut node = Node {
                name: name.clone(),
                attributes,
                ..Node::default()
            };
            let mut xml = format!("<{name}");
            for (n, v) in &node.attributes {
                xml.push_str(&format!(" {n}=\"{}\"", escape(v, true, self.ascii)));
            }
            if self_closing {
                xml.push_str("/>");
                node.xml = xml;
                return Some(node);
            }
            let mut inner = String::new();
            loop {
                let r = self.rest();
                if r.is_empty() {
                    return None;
                }
                if r.starts_with("</") {
                    let end = r.find('>')?;
                    self.pos += end + 1;
                    break;
                }
                if r.starts_with('<') {
                    if let Some(raw) = self.skip_misc() {
                        inner.push_str(&raw);
                        continue;
                    }
                    let child = self.element()?;
                    inner.push_str(&child.xml);
                    node.children.push(child);
                    continue;
                }
                let end = r.find('<').unwrap_or(r.len());
                inner.push_str(&escape(&decode(&r[..end]), false, self.ascii));
                self.pos += end;
            }
            if inner.is_empty() {
                xml.push_str("/>");
            } else {
                xml.push('>');
                xml.push_str(&inner);
                xml.push_str(&format!("</{name}>"));
            }
            node.xml = xml;
            Some(node)
        }
    }

    /// The index of the `>` that ends a tag (quotes respected).
    fn tag_end(r: &str) -> Option<usize> {
        let mut quote = None;
        for (i, c) in r.char_indices() {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '>') => return Some(i),
                _ => {}
            }
        }
        None
    }

    fn attributes(s: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut rest = s.trim_start();
        while !rest.is_empty() {
            let Some(eq) = rest.find('=') else { break };
            let name = rest[..eq].trim().to_owned();
            let after = rest[eq + 1..].trim_start();
            let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                break;
            };
            let Some(end) = after[1..].find(q) else { break };
            // Attribute value normalization: white space characters become spaces.
            let value = decode(&after[1..1 + end].replace(['\n', '\t', '\r'], " "));
            out.push((name, value));
            rest = after[end + 2..].trim_start();
        }
        out
    }

    /// The root element of a document.
    pub(super) fn parse(text: &str) -> Option<Node> {
        let ascii = !text
            .trim_start()
            .strip_prefix("<?xml")
            .and_then(|d| d.find("?>").map(|e| d[..e].contains("encoding")))
            .unwrap_or(false);
        let mut r = Reader {
            s: text,
            pos: 0,
            ascii,
        };
        loop {
            let len = r.rest().trim_start().len();
            r.pos = text.len() - len;
            if r.rest().starts_with('<') {
                if r.skip_misc().is_some() {
                    continue;
                }
                return r.element();
            }
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_xml_of_children() {
        let root = xml::parse(
            "<svg role=\"img\" xmlns=\"http://www.w3.org/2000/svg\" fill=\"none\"\n  viewbox=\"0 0 20 20\">\n  <path fill=\"currentColor\"\n    d=\"M1\">\n  </path>\n  <g><circle r='2'></circle></g>\n</svg>",
        )
        .unwrap();
        let content: String = root.children.iter().map(|c| c.xml.clone()).collect();
        assert_eq!(
            content,
            "<path fill=\"currentColor\" d=\"M1\">\n  </path><g><circle r=\"2\"/></g>"
        );
        assert_eq!(root.attributes.len(), 4);
    }

    #[test]
    #[cfg(feature = "drupal-themes")]
    fn icon_ids_from_patterns() {
        assert_eq!(
            icon_id_from_filename("prefix_corge_suffix", "prefix_{icon_id}_suffix"),
            "corge"
        );
        assert_eq!(
            icon_id_from_filename("fred_group", "{icon_id}_group"),
            "fred"
        );
        assert!(wildcard_match("prefix_*_suffix", "prefix_quux_suffix"));
        assert!(!wildcard_match("prefix_*_suffix", "garply_suffix"));
    }
}
