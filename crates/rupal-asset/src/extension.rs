//! The extensions that library discovery needs: enabled modules, known
//! themes and their paths (`module_handler`, `extension.path.resolver`).

use indexmap::IndexMap;

/// The type of the extension that provides a library file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKind {
    /// `core` (`core/core.libraries.yml`).
    Core,
    /// An enabled module (or the install profile).
    Module,
    /// Anything else is treated as a theme (PHP: `moduleExists()` is false).
    Theme,
}

/// One extension: name, path relative to the app root, module weight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionRef {
    /// Machine name.
    pub name: String,
    /// Path relative to the app root, for example `core/modules/node`.
    pub path: String,
    /// Module weight (`core.extension:module`); 0 for themes.
    pub weight: i64,
}

/// Enabled modules (in `getModuleList()` order) and all known themes
/// (`extension.list.theme`: installed or not), with the installed themes.
#[derive(Debug, Clone, Default)]
pub struct ExtensionList {
    modules: IndexMap<String, ExtensionRef>,
    themes: IndexMap<String, ExtensionRef>,
    installed_themes: Vec<String>,
}

impl ExtensionList {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an enabled module (call in module list order).
    pub fn add_module(&mut self, name: &str, path: &str, weight: i64) {
        self.modules.insert(
            name.to_owned(),
            ExtensionRef {
                name: name.to_owned(),
                path: path.to_owned(),
                weight,
            },
        );
    }

    /// Adds a known theme; `installed` themes are scanned for components.
    pub fn add_theme(&mut self, name: &str, path: &str, installed: bool) {
        self.themes.insert(
            name.to_owned(),
            ExtensionRef {
                name: name.to_owned(),
                path: path.to_owned(),
                weight: 0,
            },
        );
        if installed && !self.installed_themes.iter().any(|t| t == name) {
            self.installed_themes.push(name.to_owned());
        }
    }

    /// `moduleHandler->moduleExists()`.
    pub fn module_exists(&self, name: &str) -> bool {
        self.modules.contains_key(name)
    }

    /// The enabled modules in order.
    pub fn modules(&self) -> impl Iterator<Item = &ExtensionRef> {
        self.modules.values()
    }

    /// The installed themes in order.
    pub fn installed_themes(&self) -> impl Iterator<Item = &ExtensionRef> {
        self.installed_themes
            .iter()
            .filter_map(|name| self.themes.get(name))
    }

    /// A known theme.
    pub fn theme(&self, name: &str) -> Option<&ExtensionRef> {
        self.themes.get(name)
    }

    /// The kind of an extension name, as `buildByExtension()` decides it.
    pub fn kind(&self, name: &str) -> ExtensionKind {
        if name == "core" {
            ExtensionKind::Core
        } else if self.module_exists(name) {
            ExtensionKind::Module
        } else {
            ExtensionKind::Theme
        }
    }

    /// `ExtensionPathResolver::getPath()` for the kind of `name`: `core` for
    /// core, an empty string for an unknown extension (PHP logs a warning).
    pub fn path(&self, name: &str) -> &str {
        match self.kind(name) {
            ExtensionKind::Core => "core",
            ExtensionKind::Module => self.modules.get(name).map_or("", |e| e.path.as_str()),
            ExtensionKind::Theme => self.themes.get(name).map_or("", |e| e.path.as_str()),
        }
    }
}
