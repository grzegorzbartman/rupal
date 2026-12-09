//! `hook_theme()` as typed data, registered by each extension.
//!
//! A module crate registers what PHP finds by reflection at runtime: its
//! `hook_theme()` definitions ([`ThemeHookDef`]), the preprocess hooks it
//! implements (`preprocess_block`, ...), and its
//! `hook_theme_registry_alter()`:
//!
//! ```ignore
//! rupal_theme::register_extension_theme!(module "node", registration);
//!
//! pub fn registration() -> ExtensionTheme {
//!     ExtensionTheme {
//!         hooks: vec![ThemeHookDef::new("node").render_element("elements")
//!             .initial_preprocess("Drupal\\node\\Hook\\NodeThemeHooks:preprocessNode")],
//!         preprocess: vec!["preprocess_html".into()],
//!         registry_alter: None,
//!     }
//! }
//! ```
//!
//! [`RegistrySources::input`] makes the [`RegistryInput`] of
//! [`crate::Registry::build`] from the registrations of the enabled modules
//! and the theme chain; templates come from template discovery.

pub mod core;
mod recorded;

use std::collections::BTreeMap;

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::registry::{ExtensionHooks, RegistryAlter, RegistryInput, TemplateFile, ThemeExtension};

/// One key of a `hook_theme()` definition. The order of the keys is the
/// order of the PHP source (it is the key order of the registry entry).
#[derive(Debug, Clone, PartialEq)]
pub enum HookProperty {
    /// `variables`: name => default value.
    Variables(Vec<(String, Value)>),
    /// `render element`.
    RenderElement(String),
    /// `template` (without `.html.twig`).
    Template(String),
    /// `path` of the template folder.
    Path(String),
    /// `path` of a folder of the registering extension (`templates`):
    /// `<extension path>/<folder>`, like PHP's `getPath('views') .
    /// '/templates'`.
    ExtensionFolder(String),
    /// `base hook`.
    BaseHook(String),
    /// `file` (an include file of the extension).
    File(String),
    /// `pattern` (suggestion prefix, for example `block__`).
    Pattern(String),
    /// `initial preprocess` (`Class:method`, a [`crate::PreprocessRegistry`] name).
    InitialPreprocess(String),
}

impl HookProperty {
    fn key(&self) -> &'static str {
        match self {
            HookProperty::Variables(_) => "variables",
            HookProperty::RenderElement(_) => "render element",
            HookProperty::Template(_) => "template",
            HookProperty::Path(_) | HookProperty::ExtensionFolder(_) => "path",
            HookProperty::BaseHook(_) => "base hook",
            HookProperty::File(_) => "file",
            HookProperty::Pattern(_) => "pattern",
            HookProperty::InitialPreprocess(_) => "initial preprocess",
        }
    }

    fn value(&self, extension_path: &str) -> Value {
        match self {
            HookProperty::ExtensionFolder(folder) => {
                Value::str(&format!("{extension_path}/{folder}"))
            }
            HookProperty::Variables(vars) => {
                let mut a = PhpArray::new();
                for (k, v) in vars {
                    a.insert(ArrayKey::php(k.as_bytes()), v.clone());
                }
                Value::Array(a)
            }
            HookProperty::RenderElement(s)
            | HookProperty::Template(s)
            | HookProperty::Path(s)
            | HookProperty::BaseHook(s)
            | HookProperty::File(s)
            | HookProperty::Pattern(s)
            | HookProperty::InitialPreprocess(s) => Value::str(s),
        }
    }
}

/// One theme hook of `hook_theme()`.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeHookDef {
    /// The hook name (`block`, `block__system_menu_block`).
    pub hook: String,
    /// The definition keys, in source order.
    pub properties: Vec<HookProperty>,
}

impl ThemeHookDef {
    /// A hook without keys (a theme that overrides only the template).
    pub fn new(hook: impl Into<String>) -> Self {
        Self {
            hook: hook.into(),
            properties: Vec::new(),
        }
    }

    fn with(mut self, p: HookProperty) -> Self {
        self.properties.push(p);
        self
    }

    /// `variables`: name => default value.
    pub fn variables<const N: usize>(self, vars: [(&str, Value); N]) -> Self {
        self.with(HookProperty::Variables(
            vars.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        ))
    }

    /// `render element`.
    pub fn render_element(self, name: &str) -> Self {
        self.with(HookProperty::RenderElement(name.to_owned()))
    }

    /// `template`.
    pub fn template(self, template: &str) -> Self {
        self.with(HookProperty::Template(template.to_owned()))
    }

    /// `path`.
    pub fn path(self, path: &str) -> Self {
        self.with(HookProperty::Path(path.to_owned()))
    }

    /// `base hook`.
    pub fn base_hook(self, hook: &str) -> Self {
        self.with(HookProperty::BaseHook(hook.to_owned()))
    }

    /// `file`.
    pub fn file(self, file: &str) -> Self {
        self.with(HookProperty::File(file.to_owned()))
    }

    /// `pattern`.
    pub fn pattern(self, pattern: &str) -> Self {
        self.with(HookProperty::Pattern(pattern.to_owned()))
    }

    /// `initial preprocess`.
    pub fn initial_preprocess(self, callback: &str) -> Self {
        self.with(HookProperty::InitialPreprocess(callback.to_owned()))
    }

    /// `path`: a folder of the registering extension (`templates`).
    pub fn extension_folder(self, folder: &str) -> Self {
        self.with(HookProperty::ExtensionFolder(folder.to_owned()))
    }

    /// The PHP definition array.
    pub fn to_php(&self) -> PhpArray {
        self.to_php_at("")
    }

    /// The PHP definition array of the extension at `extension_path`.
    pub fn to_php_at(&self, extension_path: &str) -> PhpArray {
        let mut a = PhpArray::new();
        for p in &self.properties {
            a.insert(p.key(), p.value(extension_path));
        }
        a
    }
}

/// The `hook_theme()` return value of a list of definitions (a later
/// definition of the same hook replaces the earlier one, like
/// `array_merge()`).
pub fn hooks_to_php(defs: &[ThemeHookDef]) -> PhpArray {
    hooks_to_php_at(defs, "")
}

/// [`hooks_to_php`] of the extension at `extension_path`.
pub fn hooks_to_php_at(defs: &[ThemeHookDef], extension_path: &str) -> PhpArray {
    let mut a = PhpArray::new();
    for d in defs {
        a.insert(
            ArrayKey::php(d.hook.as_bytes()),
            Value::Array(d.to_php_at(extension_path)),
        );
    }
    a
}

/// `[]` (a default value).
pub fn empty() -> Value {
    Value::Array(PhpArray::new())
}

/// A PHP list (a default value).
pub fn list<const N: usize>(items: [Value; N]) -> Value {
    let mut a = PhpArray::new();
    for v in items {
        a.push(v);
    }
    Value::Array(a)
}

/// A PHP map (a default value).
pub fn map<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(ArrayKey::php(k.as_bytes()), v);
    }
    Value::Array(a)
}

/// What one module or theme adds to the theme registry.
#[derive(Debug, Clone, Default)]
pub struct ExtensionTheme {
    /// `hook_theme()`.
    pub hooks: Vec<ThemeHookDef>,
    /// The preprocess hooks it implements, without the extension prefix:
    /// `preprocess` (all hooks), `preprocess_block`,
    /// `preprocess_field__node` (a suggestion).
    pub preprocess: Vec<String>,
    /// `hook_theme_registry_alter()`.
    pub registry_alter: Option<RegistryAlter>,
}

/// Whether a registration is a module's or a theme's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKind {
    /// A module (or an install profile).
    Module,
    /// A theme.
    Theme,
}

/// A link-time registration ([`register_extension_theme!`]).
#[derive(Debug)]
pub struct ThemeRegistration {
    /// The extension machine name.
    pub extension: &'static str,
    /// Module or theme.
    pub kind: ExtensionKind,
    /// Builds the data.
    pub build: fn() -> ExtensionTheme,
}

inventory::collect!(ThemeRegistration);

/// Registers the theme registry data of a module or a theme.
///
/// ```ignore
/// rupal_theme::register_extension_theme!(module "node", registration);
/// rupal_theme::register_extension_theme!(theme "olivero", registration);
/// ```
#[macro_export]
macro_rules! register_extension_theme {
    (module $name:literal, $build:path) => {
        $crate::__private::inventory::submit! {
            $crate::hook_theme::ThemeRegistration {
                extension: $name,
                kind: $crate::hook_theme::ExtensionKind::Module,
                build: $build,
            }
        }
    };
    (theme $name:literal, $build:path) => {
        $crate::__private::inventory::submit! {
            $crate::hook_theme::ThemeRegistration {
                extension: $name,
                kind: $crate::hook_theme::ExtensionKind::Theme,
                build: $build,
            }
        }
    };
}

/// An error in the registrations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationError {
    /// Two registrations for one extension (a stand-in in
    /// `hook_theme/recorded.rs` and the module crate).
    #[error("two theme registrations for the {kind:?} {extension}")]
    Duplicate {
        /// The extension.
        extension: String,
        /// Module or theme.
        kind: ExtensionKind,
    },
}

/// The linked registration of an extension.
///
/// # Errors
///
/// [`RegistrationError::Duplicate`] when two crates register it.
pub fn registration(
    extension: &str,
    kind: ExtensionKind,
) -> Result<Option<ExtensionTheme>, RegistrationError> {
    let mut found = inventory::iter::<ThemeRegistration>
        .into_iter()
        .filter(|r| r.extension == extension && r.kind == kind);
    let first = found.next();
    if found.next().is_some() {
        return Err(RegistrationError::Duplicate {
            extension: extension.to_owned(),
            kind,
        });
    }
    Ok(first.map(|r| (r.build)()))
}

/// The names of all linked registrations of one kind, sorted.
pub fn registered(kind: ExtensionKind) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = inventory::iter::<ThemeRegistration>
        .into_iter()
        .filter(|r| r.kind == kind)
        .map(|r| r.extension)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// One extension of the registry build: name and path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionPath {
    /// The machine name.
    pub name: String,
    /// The path from the Drupal root (`core/modules/node`).
    pub path: String,
}

/// One theme of the active theme chain, with its template files (from
/// [`crate::discover_templates`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSource {
    /// The theme name.
    pub name: String,
    /// The theme path.
    pub path: String,
    /// The `*.html.twig` files of the theme folder, in scan order.
    pub templates: Vec<TemplateFile>,
}

/// What the registry of one theme is built from: the enabled modules and
/// the theme chain. The data comes from the registrations.
#[derive(Debug, Clone, Default)]
pub struct RegistrySources {
    /// The enabled modules in module order (weight, then name; the install
    /// profile last), with their paths.
    pub modules: Vec<ExtensionPath>,
    /// The theme engine of the theme chain (`twig`).
    pub engine: Option<String>,
    /// The base themes, the root first.
    pub base_themes: Vec<ThemeSource>,
    /// The active theme.
    pub theme: Option<ThemeSource>,
}

impl RegistrySources {
    /// The [`RegistryInput`] from the linked registrations.
    ///
    /// Suggestion preprocess candidates (`node_preprocess_field__node`) are
    /// the suggestion preprocess hooks of all registered extensions, like
    /// PHP's list of defined functions (the build keeps only those of the
    /// enabled modules and the theme chain).
    ///
    /// # Errors
    ///
    /// [`RegistrationError::Duplicate`] when an extension is registered twice.
    pub fn input(&self) -> Result<RegistryInput, RegistrationError> {
        let mut input = RegistryInput {
            module_list: self.modules.iter().map(|m| m.name.clone()).collect(),
            engine: self.engine.clone(),
            ..RegistryInput::default()
        };
        let mut module_preprocess: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for m in &self.modules {
            let Some(data) = registration(&m.name, ExtensionKind::Module)? else {
                continue;
            };
            for hook in &data.preprocess {
                module_preprocess
                    .entry(hook.clone())
                    .or_default()
                    .push(m.name.clone());
            }
            if !data.hooks.is_empty() {
                input.modules.push(ExtensionHooks {
                    name: m.name.clone(),
                    path: m.path.clone(),
                    hooks: hooks_to_php_at(&data.hooks, &m.path),
                });
            }
            if let Some(alter) = data.registry_alter {
                input.module_alters.push((m.name.clone(), alter));
            }
        }
        input.module_preprocess = module_preprocess;
        let theme = |t: &ThemeSource| -> Result<ThemeExtension, RegistrationError> {
            let data = registration(&t.name, ExtensionKind::Theme)?.unwrap_or_default();
            Ok(ThemeExtension {
                name: t.name.clone(),
                path: t.path.clone(),
                hooks: hooks_to_php_at(&data.hooks, &t.path),
                implements: data.preprocess,
                templates: t.templates.clone(),
            })
        };
        for t in &self.base_themes {
            input.base_themes.push(theme(t)?);
            if let Some(alter) =
                registration(&t.name, ExtensionKind::Theme)?.and_then(|d| d.registry_alter)
            {
                input.theme_alters.push((t.name.clone(), alter));
            }
        }
        if let Some(t) = &self.theme {
            input.theme = Some(theme(t)?);
            if let Some(alter) =
                registration(&t.name, ExtensionKind::Theme)?.and_then(|d| d.registry_alter)
            {
                input.theme_alters.push((t.name.clone(), alter));
            }
        }
        // getPrefixGroupedUserFunctions() over the suggestion preprocess
        // implementations; preprocess_for_suggestions of hook_data.
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for kind in [ExtensionKind::Module, ExtensionKind::Theme] {
            for name in registered(kind) {
                let Some(data) = registration(name, kind)? else {
                    continue;
                };
                for hook in data.preprocess.iter().filter(|h| h.contains("__")) {
                    let function = format!("{name}_{hook}");
                    let prefix = function.split('_').next().unwrap_or_default().to_owned();
                    match groups.iter_mut().find(|(p, _)| *p == prefix) {
                        Some((_, list)) => list.push(function.clone()),
                        None => groups.push((prefix, vec![function.clone()])),
                    }
                    let kind_name = match kind {
                        ExtensionKind::Module => "module",
                        ExtensionKind::Theme => "theme",
                    };
                    input
                        .preprocess_for_suggestions
                        .insert(function, kind_name.to_owned());
                }
            }
        }
        input.suggestion_candidates = groups;
        Ok(input)
    }
}
