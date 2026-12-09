//! Rupal's own templates and themes.
//!
//! - **Themes** are Rust data crates under `themes/` (`rupal_base`,
//!   `rupal_admin`, `rupal_front`, `rupal_demo`): name, label, base theme, regions, stylesheets, scripts,
//!   default block placements and the embedded files (templates, CSS, JS).
//!   [`themes()`] lists the built-in ones.
//! - **Templates** are plain Jinja2 (MiniJinja syntax) files named
//!   `<hook-with-dashes>.html.jinja`. [`Templates`] finds a template in the
//!   active theme, then in its base themes; a site can override any of them
//!   at runtime with files in an override directory ([`override_dir()`],
//!   `RUPAL_THEME_DIR`), which also overrides the theme's CSS and JS.
//!   The engine (filters, functions, printing of render arrays, `Attribute`
//!   objects) is the MiniJinja environment of `rupal-twig`, which loads
//!   names that end in `.jinja` without the Twig translator. The template
//!   API is documented in `docs/guides/templates.md`.
//! - **Assets**: the theme's files are served by `rupal serve` below
//!   [`ASSET_PREFIX`] ([`asset()`], [`asset_url()`]). Rupal's asset
//!   libraries, the mapping of Drupal library names and the aggregates:
//!   [`libraries`], [`library_map`].
//!
//! Nothing here reads a Drupal file.

pub mod libraries;
pub mod library_map;

use std::borrow::Cow;
use std::path::PathBuf;

use rupal_php_compat::{PhpArray, Value};

/// The URL prefix of theme assets: `/rupal/themes/<theme>/<path>`.
pub const ASSET_PREFIX: &str = "/rupal/themes/";

/// The suffix of Rupal template names.
pub const TEMPLATE_SUFFIX: &str = ".html.jinja";

/// A block placed by a theme when it is enabled (`block_theme_initialize()`
/// has no blocks to copy for a new theme; the theme declares its own).
#[derive(Debug, Clone, Copy)]
pub struct BlockPlacement {
    /// The block ID suffix: the config is `block.block.<theme>_<id>`.
    pub id: &'static str,
    /// The block plugin ID (`system_main_block`).
    pub plugin: &'static str,
    /// The provider of the plugin (`system`, `core`, `help`).
    pub provider: &'static str,
    /// The region.
    pub region: &'static str,
    /// The weight in the region.
    pub weight: i64,
    /// The block label (`settings.label`).
    pub label: &'static str,
    /// `settings.label_display`: `visible` when true, `0` otherwise.
    pub label_visible: bool,
    /// More plugin settings: `true`/`false` and integers are typed.
    pub settings: &'static [(&'static str, &'static str)],
}

/// One built-in theme.
#[derive(Debug, Clone, Copy)]
pub struct ThemeDefinition {
    /// Machine name.
    pub name: &'static str,
    /// Human label.
    pub label: &'static str,
    /// Description.
    pub description: &'static str,
    /// The base theme (templates and assets are inherited).
    pub base_theme: Option<&'static str>,
    /// Region machine names and labels, in order.
    pub regions: &'static [(&'static str, &'static str)],
    /// The theme's own stylesheets (paths below its `files/`).
    pub stylesheets: &'static [&'static str],
    /// The theme's own scripts (paths below its `files/`), loaded with
    /// `defer` at the end of `<head>`.
    pub scripts: &'static [&'static str],
    /// Scripts loaded with `async` (they run while the page streams:
    /// BigPipe placeholders).
    pub async_scripts: &'static [&'static str],
    /// More libraries besides `global` (stylesheets and scripts):
    /// (name, stylesheets, scripts); loaded when an attached Drupal library
    /// maps to them ([`library_map`]).
    pub libraries: &'static [LibraryTuple],
    /// The blocks the theme places when it is enabled.
    pub blocks: &'static [BlockPlacement],
    /// The `request_path` visibility of placed blocks: (block id, pages,
    /// negate).
    pub block_visibility: &'static [(&'static str, &'static str, bool)],
    /// The regions of the Navigation sidebar (`navigation-sidebar.html.jinja`
    /// of `rupal_base`): a menu block placed there renders with the theme
    /// hook `menu__<menu>__navigation`.
    pub navigation_regions: &'static [&'static str],
    /// The embedded files: path below `files/` => bytes.
    pub files: &'static [(&'static str, &'static [u8])],
}

impl ThemeDefinition {
    /// The embedded file at `path` (below `files/`).
    pub fn file(&self, path: &str) -> Option<&'static [u8]> {
        self.files
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| *bytes)
    }
}

macro_rules! theme_definition {
    ($krate:ident) => {
        ThemeDefinition {
            name: $krate::NAME,
            label: $krate::LABEL,
            description: $krate::DESCRIPTION,
            base_theme: $krate::BASE_THEME,
            regions: $krate::REGIONS,
            stylesheets: $krate::STYLESHEETS,
            scripts: $krate::SCRIPTS,
            async_scripts: $krate::ASYNC_SCRIPTS,
            libraries: $krate::LIBRARIES,
            blocks: &[],
            block_visibility: &[],
            navigation_regions: &[],
            files: $krate::FILES,
        }
    };
}

/// A library as the theme crates declare it: (name, stylesheets, scripts).
pub type LibraryTuple = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// A block placement as the theme crates declare it: (id, plugin, provider,
/// region, weight, label, label visible, settings).
type BlockTuple = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i64,
    &'static str,
    bool,
    &'static [(&'static str, &'static str)],
);

fn convert_blocks(blocks: &'static [BlockTuple]) -> Vec<BlockPlacement> {
    blocks
        .iter()
        .map(
            |&(id, plugin, provider, region, weight, label, label_visible, settings)| {
                BlockPlacement {
                    id,
                    plugin,
                    provider,
                    region,
                    weight,
                    label,
                    label_visible,
                    settings,
                }
            },
        )
        .collect()
}

static THEMES: std::sync::LazyLock<Vec<ThemeDefinition>> = std::sync::LazyLock::new(|| {
    let base_blocks: &'static [BlockPlacement] =
        Vec::leak(convert_blocks(rupal_theme_rupal_base::BLOCKS));
    let admin_blocks: &'static [BlockPlacement] =
        Vec::leak(convert_blocks(rupal_theme_rupal_admin::BLOCKS));
    let front_blocks: &'static [BlockPlacement] =
        Vec::leak(convert_blocks(rupal_theme_rupal_front::BLOCKS));
    let demo_blocks: &'static [BlockPlacement] =
        Vec::leak(convert_blocks(rupal_theme_rupal_demo::BLOCKS));
    vec![
        ThemeDefinition {
            blocks: base_blocks,
            ..theme_definition!(rupal_theme_rupal_base)
        },
        ThemeDefinition {
            blocks: admin_blocks,
            navigation_regions: rupal_theme_rupal_admin::NAVIGATION_REGIONS,
            ..theme_definition!(rupal_theme_rupal_admin)
        },
        ThemeDefinition {
            blocks: front_blocks,
            block_visibility: rupal_theme_rupal_front::BLOCK_VISIBILITY,
            navigation_regions: rupal_theme_rupal_front::NAVIGATION_REGIONS,
            ..theme_definition!(rupal_theme_rupal_front)
        },
        ThemeDefinition {
            blocks: demo_blocks,
            block_visibility: rupal_theme_rupal_demo::BLOCK_VISIBILITY,
            ..theme_definition!(rupal_theme_rupal_demo)
        },
    ]
});

/// The built-in Rupal themes.
pub fn themes() -> &'static [ThemeDefinition] {
    &THEMES
}

/// The built-in theme `name`.
pub fn theme(name: &str) -> Option<&'static ThemeDefinition> {
    themes().iter().find(|t| t.name == name)
}

/// Whether `name` is a Rupal theme (rendered with Rupal's templates and
/// assets only).
pub fn is_rupal_theme(name: &str) -> bool {
    theme(name).is_some()
}

/// The theme hook of a menu block's content in the region `region` of the
/// theme `theme`: `menu__<menu>__navigation` in a navigation region of a
/// Rupal theme ([`ThemeDefinition::navigation_regions`]), `None` otherwise
/// (`hook` is the menu block's `#theme`, `menu__<menu>`). The theme manager
/// falls back to `menu__<menu>` and `menu` when no template has the name.
pub fn navigation_menu_hook(theme_name: &str, region: &str, hook: &str) -> Option<String> {
    if !hook.starts_with("menu__") {
        return None;
    }
    theme(theme_name)
        .filter(|t| t.navigation_regions.contains(&region))
        .map(|_| format!("{hook}__navigation"))
}

/// The theme and its base themes, the theme first.
pub fn chain(name: &str) -> Vec<&'static ThemeDefinition> {
    let mut out: Vec<&'static ThemeDefinition> = Vec::new();
    let mut next = theme(name);
    while let Some(t) = next {
        if out.iter().any(|o| o.name == t.name) {
            break;
        }
        out.push(t);
        next = t.base_theme.and_then(theme);
    }
    out
}

/// The template name of a theme hook or suggestion:
/// `form_element` => `form-element.html.jinja`, `page__admin` =>
/// `page--admin.html.jinja`.
pub fn template_name(hook: &str) -> String {
    format!(
        "{}{TEMPLATE_SUFFIX}",
        hook.replace("__", "\u{0}")
            .replace('_', "-")
            .replace('\u{0}', "--")
    )
}

/// The environment variable of the theme override directory.
pub const THEME_DIR_ENV: &str = "RUPAL_THEME_DIR";

/// The theme override directory of the process (`RUPAL_THEME_DIR`): a file
/// `<dir>/<theme>/<path>` wins over the embedded file `<path>` of the theme
/// (`<dir>/rupal_base/templates/page.html.jinja`,
/// `<dir>/rupal_admin/css/content.css`), and `<dir>/templates/<name>`
/// overrides a template for every theme. Read once.
pub fn override_dir() -> Option<&'static PathBuf> {
    static DIR: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| {
        std::env::var_os(THEME_DIR_ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    });
    DIR.as_ref()
}

/// A safe relative path (no `..`, not absolute).
fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.split('/').any(|p| p == ".." || p.is_empty())
}

/// The bytes of the theme file `path` of `t`: the override, else the
/// embedded file.
fn theme_file(
    dir: Option<&PathBuf>,
    t: &ThemeDefinition,
    path: &str,
) -> Option<Cow<'static, [u8]>> {
    if !safe(path) {
        return None;
    }
    if let Some(dir) = dir
        && let Ok(bytes) = std::fs::read(dir.join(t.name).join(path))
    {
        return Some(Cow::Owned(bytes));
    }
    t.file(path).map(Cow::Borrowed)
}

/// The template lookup of one active theme.
#[derive(Debug, Clone)]
pub struct Templates {
    chain: Vec<&'static ThemeDefinition>,
    override_dir: Option<PathBuf>,
}

impl Templates {
    /// The templates of the Rupal theme `name` with the process's override
    /// directory ([`override_dir()`]); `None` for another theme.
    pub fn new(name: &str) -> Option<Self> {
        let chain = chain(name);
        if chain.is_empty() {
            return None;
        }
        Some(Self {
            chain,
            override_dir: override_dir().cloned(),
        })
    }

    /// Sets the override directory (see [`override_dir()`] for the layout).
    pub fn with_override_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.override_dir = dir;
        self
    }

    /// The active theme.
    pub fn theme(&self) -> &'static ThemeDefinition {
        self.chain[0]
    }

    /// The source of the template `name`: the first theme of the chain
    /// that has it (override first), then `<dir>/templates/<name>`.
    /// `@<theme>/<name>` names the template of one theme of the chain (an
    /// override extends the base theme's template with it).
    pub fn source(&self, name: &str) -> Option<String> {
        let dir = self.override_dir.as_ref();
        let text = |b: Cow<'static, [u8]>| String::from_utf8_lossy(&b).into_owned();
        if let Some(rest) = name.strip_prefix('@') {
            let (theme, file) = rest.split_once('/')?;
            let t = self.chain.iter().find(|t| t.name == theme)?;
            return theme_file(dir, t, &format!("templates/{file}")).map(text);
        }
        if !safe(name) {
            return None;
        }
        let path = format!("templates/{name}");
        if let Some(d) = dir {
            for t in &self.chain {
                if let Ok(s) = std::fs::read_to_string(d.join(t.name).join(&path)) {
                    return Some(s);
                }
            }
            if let Ok(s) = std::fs::read_to_string(d.join(&path)) {
                return Some(s);
            }
        }
        self.chain.iter().find_map(|t| {
            t.file(&path)
                .map(|b| String::from_utf8_lossy(b).into_owned())
        })
    }

    /// Whether the template `name` exists.
    pub fn has(&self, name: &str) -> bool {
        self.source(name).is_some()
    }

    /// The first template of `hooks` (most specific first) that exists.
    pub fn resolve<'a>(&self, hooks: impl IntoIterator<Item = &'a str>) -> Option<String> {
        hooks
            .into_iter()
            .map(template_name)
            .find(|name| self.has(name))
    }

    /// The names of all embedded templates of the chain (no duplicates).
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for t in &self.chain {
            for (p, _) in t.files {
                if let Some(n) = p.strip_prefix("templates/")
                    && !out.iter().any(|o| o == n)
                {
                    out.push(n.to_owned());
                }
            }
        }
        out.sort();
        out
    }
}

/// A theme file to serve.
#[derive(Debug, Clone)]
pub struct Asset {
    /// The bytes.
    pub bytes: Cow<'static, [u8]>,
    /// The `Content-Type`.
    pub content_type: &'static str,
}

/// The file `path` of the theme `name` (not its base themes: each URL names
/// the theme that ships the file), with the override directory. Templates
/// are not served.
pub fn asset(name: &str, path: &str) -> Option<Asset> {
    if path.starts_with("templates/") {
        return None;
    }
    let bytes = theme_file(override_dir(), theme(name)?, path)?;
    let ext = path.rsplit('.').next().unwrap_or_default();
    let content_type = match ext {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/vnd.microsoft.icon",
        "woff2" => "font/woff2",
        "jpg" | "jpeg" => "image/jpeg",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    Some(Asset {
        bytes,
        content_type,
    })
}

/// FNV-1a 64 of `bytes`: the cache-busting query of asset URLs.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The URL of the file `path` of the theme `name` with a version query of
/// its content (`/rupal/themes/rupal_base/css/base.css?v=1a2b3c4d`).
pub fn asset_url(name: &str, path: &str) -> Option<String> {
    let bytes = theme_file(override_dir(), theme(name)?, path)?;
    Some(format!(
        "{ASSET_PREFIX}{name}/{path}?v={:08x}",
        fnv(&bytes) & 0xffff_ffff
    ))
}

/// The stylesheet URLs of a page in the theme `name`: base themes first.
pub fn stylesheet_urls(name: &str) -> Vec<String> {
    chain(name)
        .iter()
        .rev()
        .flat_map(|t| t.stylesheets.iter().filter_map(|p| asset_url(t.name, p)))
        .collect()
}

/// The script URLs of a page in the theme `name`: base themes first.
pub fn script_urls(name: &str) -> Vec<String> {
    chain(name)
        .iter()
        .rev()
        .flat_map(|t| t.scripts.iter().filter_map(|p| asset_url(t.name, p)))
        .collect()
}

/// The `async` script URLs of a page in the theme `name`: base themes first.
pub fn async_script_urls(name: &str) -> Vec<String> {
    chain(name)
        .iter()
        .rev()
        .flat_map(|t| t.async_scripts.iter().filter_map(|p| asset_url(t.name, p)))
        .collect()
}

fn typed(v: &str) -> Value {
    match v {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => v.parse::<i64>().map_or_else(|_| Value::str(v), Value::Int),
    }
}

/// The `block.block.*` config of the theme's own block placements, for
/// enabling the theme on a site. `uuid` makes one UUID per block.
pub fn block_configs(name: &str, uuid: &mut dyn FnMut() -> String) -> Vec<(String, PhpArray)> {
    let Some(t) = theme(name) else {
        return Vec::new();
    };
    t.blocks
        .iter()
        .map(|b| {
            let id = format!("{}_{}", t.name, b.id);
            let mut settings = PhpArray::new();
            settings.insert("id", Value::str(b.plugin));
            settings.insert("label", Value::str(b.label));
            settings.insert(
                "label_display",
                Value::str(if b.label_visible { "visible" } else { "0" }),
            );
            settings.insert("provider", Value::str(b.provider));
            for (k, v) in b.settings {
                settings.insert(*k, typed(v));
            }
            let mut modules = PhpArray::new();
            if b.provider != "core" {
                modules.push(Value::str(b.provider));
            }
            let mut themes = PhpArray::new();
            themes.push(Value::str(t.name));
            let mut dependencies = PhpArray::new();
            if b.plugin.starts_with("system_menu_block:") {
                let mut config = PhpArray::new();
                config.push(Value::str(&format!(
                    "system.menu.{}",
                    b.plugin.trim_start_matches("system_menu_block:")
                )));
                dependencies.insert("config", Value::Array(config));
            }
            if !modules.is_empty() {
                dependencies.insert("module", Value::Array(modules));
            }
            dependencies.insert("theme", Value::Array(themes));
            let mut c = PhpArray::new();
            c.insert("uuid", Value::str(&uuid()));
            c.insert("langcode", Value::str("en"));
            c.insert("status", Value::Bool(true));
            c.insert("dependencies", Value::Array(dependencies));
            c.insert("id", Value::str(&id));
            c.insert("theme", Value::str(t.name));
            c.insert("region", Value::str(b.region));
            c.insert("weight", Value::Int(b.weight));
            c.insert("provider", Value::Null);
            c.insert("plugin", Value::str(b.plugin));
            c.insert("settings", Value::Array(settings));
            let mut visibility = PhpArray::new();
            if let Some((_, pages, negate)) =
                t.block_visibility.iter().find(|(id, _, _)| *id == b.id)
            {
                let mut condition = PhpArray::new();
                condition.insert("id", Value::str("request_path"));
                condition.insert("negate", Value::Bool(*negate));
                condition.insert("context_mapping", Value::Array(PhpArray::new()));
                condition.insert("pages", Value::str(pages));
                visibility.insert("request_path", Value::Array(condition));
            }
            c.insert("visibility", Value::Array(visibility));
            (format!("block.block.{id}"), c)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_names() {
        assert_eq!(template_name("form_element"), "form-element.html.jinja");
        assert_eq!(template_name("page__admin"), "page--admin.html.jinja");
        assert_eq!(
            template_name("menu_local_task__x_y"),
            "menu-local-task--x-y.html.jinja"
        );
    }

    /// Security follow-up S-16: htmx runs without eval, and no template or
    /// script of a Rupal theme uses an htmx feature that needs it
    /// (`hx-on*`, `hx-vars`, `js:`/`javascript:` values of `hx-vals` and
    /// `hx-headers`).
    #[test]
    fn htmx_runs_without_eval() {
        let ajax = theme("rupal_base")
            .and_then(|t| t.file("js/ajax.js"))
            .map(String::from_utf8_lossy)
            .unwrap_or_default();
        assert!(ajax.contains("htmx.config.allowEval = false;"));
        assert!(ajax.contains("meta[name=\"htmx-config\"]"));
        let mut found = Vec::new();
        for t in themes() {
            for (path, bytes) in t.files {
                if !(path.ends_with(".jinja") || path.ends_with(".js")) || path.ends_with(".min.js")
                {
                    continue;
                }
                let text = String::from_utf8_lossy(bytes);
                // Comments may name the features.
                let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
                for line in code {
                    for needle in ["hx-on", "hx-vars", "\"js:", "'js:", "javascript:"] {
                        if line.contains(needle) {
                            found.push(format!("{}/{path}: {line}", t.name));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn admin_extends_base() {
        let names: Vec<&str> = chain("rupal_admin").iter().map(|t| t.name).collect();
        assert_eq!(names, ["rupal_admin", "rupal_base"]);
        let t = Templates::new("rupal_admin").unwrap();
        // The base theme's form templates are inherited.
        assert!(t.has("form-element.html.jinja"));
        assert!(t.source("@rupal_base/page.html.jinja").is_some());
        assert!(t.source("../Cargo.toml").is_none());
        assert!(Templates::new("default_admin").is_none());
        assert!(
            stylesheet_urls("rupal_admin")[0]
                .starts_with("/rupal/themes/rupal_base/css/base.css?v=")
        );
    }

    #[test]
    fn override_dir_wins() {
        let dir = std::env::temp_dir().join(format!("rupal-template-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("rupal_base/templates")).unwrap();
        std::fs::write(
            dir.join("rupal_base/templates/links.html.jinja"),
            "override",
        )
        .unwrap();
        let t = Templates::new("rupal_admin")
            .unwrap()
            .with_override_dir(Some(dir.clone()));
        assert_eq!(t.source("links.html.jinja").as_deref(), Some("override"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn navigation_regions_render_menus_with_the_sidebar_templates() {
        let hook = |theme, region, hook| navigation_menu_hook(theme, region, hook);
        assert_eq!(
            hook("rupal_admin", "sidebar", "menu__admin").as_deref(),
            Some("menu__admin__navigation")
        );
        assert_eq!(
            hook("rupal_admin", "sidebar_footer", "menu__account").as_deref(),
            Some("menu__account__navigation")
        );
        assert_eq!(
            hook("rupal_front", "navigation", "menu__content").as_deref(),
            Some("menu__content__navigation")
        );
        // The front header's account menu keeps its own look.
        assert_eq!(hook("rupal_front", "secondary_menu", "menu__account"), None);
        // Not a menu, not a Rupal theme.
        assert_eq!(hook("rupal_admin", "sidebar", "block"), None);
        assert_eq!(hook("olivero", "sidebar", "menu__admin"), None);
        // The templates are rupal_base's, so both themes find them.
        for theme in ["rupal_admin", "rupal_front"] {
            let t = Templates::new(theme).unwrap();
            for name in [
                "navigation-sidebar.html.jinja",
                "menu--admin--navigation.html.jinja",
                "menu--content--navigation.html.jinja",
                "menu--account--navigation.html.jinja",
            ] {
                assert!(t.has(name), "{theme}: {name}");
            }
        }
    }

    #[test]
    fn blocks_of_admin_theme() {
        let mut n = 0;
        let blocks = block_configs("rupal_admin", &mut || {
            n += 1;
            format!("uuid-{n}")
        });
        assert!(
            blocks
                .iter()
                .any(|(k, _)| k == "block.block.rupal_admin_content")
        );
    }

    #[test]
    fn front_theme_extends_base_and_hides_the_login_block_on_user_pages() {
        let names: Vec<&str> = chain("rupal_front").iter().map(|t| t.name).collect();
        assert_eq!(names, ["rupal_front", "rupal_base"]);
        let t = Templates::new("rupal_front").unwrap();
        // Its own page and node templates win; the form templates come from
        // the base theme.
        assert!(
            t.source("page.html.jinja")
                .is_some_and(|s| s.contains("r-nav-toggle"))
        );
        assert!(t.has("node.html.jinja") && t.has("comment.html.jinja"));
        assert!(t.has("form-element.html.jinja"));
        let css = stylesheet_urls("rupal_front");
        assert!(css[0].starts_with("/rupal/themes/rupal_base/css/base.css?v="));
        // The base theme's stylesheets (base, the editor's) come first.
        assert!(
            css.last()
                .is_some_and(|c| c.starts_with("/rupal/themes/rupal_front/css/front.css?v="))
        );
        let blocks = block_configs("rupal_front", &mut || "uuid".to_owned());
        let block = |id: &str| {
            blocks
                .iter()
                .find(|(k, _)| k == &format!("block.block.rupal_front_{id}"))
                .map(|(_, c)| c.clone())
                .unwrap()
        };
        let login = block("login");
        assert_eq!(login.get("region").and_then(Value::as_str), Some("sidebar"));
        let condition = login
            .get("visibility")
            .and_then(Value::as_array)
            .and_then(|v| v.get("request_path"))
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(
            condition.get("pages").and_then(Value::as_str),
            Some("/user\r\n/user/*")
        );
        assert_eq!(condition.get("negate"), Some(&Value::Bool(true)));
        // The Navigation sidebar's menus.
        for (id, region) in [
            ("navigation_content", "navigation"),
            ("navigation_admin", "navigation"),
            ("navigation_account", "navigation_footer"),
        ] {
            assert_eq!(
                block(id).get("region").and_then(Value::as_str),
                Some(region)
            );
        }
        // Other blocks have no visibility conditions.
        assert!(
            block("content")
                .get("visibility")
                .and_then(Value::as_array)
                .is_some_and(PhpArray::is_empty)
        );
    }

    #[test]
    fn every_file_is_embedded() {
        // Each file under a theme's `files/` is listed in its FILES.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        for t in themes() {
            let base = root.join(t.name).join("files");
            let mut stack = vec![base.clone()];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).unwrap().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let rel = p
                        .strip_prefix(&base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    assert!(t.file(&rel).is_some(), "{}: {rel} is not in FILES", t.name);
                }
            }
        }
    }
}
