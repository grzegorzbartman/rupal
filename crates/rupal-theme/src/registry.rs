//! The theme registry: `Drupal\Core\Theme\Registry::build()` and
//! `drupal_find_theme_templates()`.
//!
//! The build works on PHP arrays, like PHP: each step is an array function
//! (`NestedArray::mergeDeep()`, `array_merge()`, `+`, `array_unique()`), and
//! the key order and the integer keys of the result are part of the
//! behavior (preprocess order). The result is read through the typed
//! [`ThemeHook`] view at runtime.

use std::collections::BTreeMap;

use rupal_component::nested_array::merge_deep;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::php::{
    arr, arr_mut, array_diff, array_merge, array_unique, empty, in_array, isset, string, strings,
    strtr, union,
};

/// `Registry::PREPROCESS_INVOKES`.
pub const PREPROCESS_INVOKES: &str = "preprocess invokes";
/// `Registry::GLOBAL_PREPROCESS`.
pub const GLOBAL_PREPROCESS: &str = "global preprocess";

/// The `hook_theme()` result of one module (or theme).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionHooks {
    /// The extension name.
    pub name: String,
    /// The extension path (`core/modules/system`).
    pub path: String,
    /// The `hook_theme()` return value: hook name => definition.
    pub hooks: PhpArray,
}

/// A template file found in a theme folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFile {
    /// The file name (`page--node.html.twig`).
    pub filename: String,
    /// The path from the Drupal root
    /// (`core/themes/default_admin/templates/page/page--node.html.twig`).
    pub uri: String,
}

/// One theme of the active theme chain.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeExtension {
    /// The theme name.
    pub name: String,
    /// The theme path (`core/themes/stark`).
    pub path: String,
    /// The theme's own `hook_theme()` result.
    pub hooks: PhpArray,
    /// The hooks that the theme implements (`theme_hook_list` of
    /// `hook_data`): `preprocess`, `preprocess_block`, ...
    pub implements: Vec<String>,
    /// The `*.html.twig` files of the theme folder, in scan order.
    pub templates: Vec<TemplateFile>,
}

/// A `hook_theme_registry_alter()` implementation.
pub type RegistryAlter = fn(&mut PhpArray);

/// The inputs of [`Registry::build`].
#[derive(Debug, Clone, Default)]
pub struct RegistryInput {
    /// The module list (prefixes of suggestion preprocess functions).
    pub module_list: Vec<String>,
    /// The `hook_theme()` results of the modules, in `invokeAllWith()` order.
    pub modules: Vec<ExtensionHooks>,
    /// `preprocess` and `preprocess_HOOK` => the modules that implement it,
    /// in `invokeAllWith()` order.
    pub module_preprocess: BTreeMap<String, Vec<String>>,
    /// The theme engine of the active theme (`twig`), if any.
    pub engine: Option<String>,
    /// The base themes, the root first.
    pub base_themes: Vec<ThemeExtension>,
    /// The active theme.
    pub theme: Option<ThemeExtension>,
    /// Suggestion preprocess function candidates grouped by the first word
    /// of the name (`getPrefixGroupedUserFunctions()`).
    pub suggestion_candidates: Vec<(String, Vec<String>)>,
    /// `preprocess_for_suggestions` of `hook_data`: function => `module` or `theme`.
    pub preprocess_for_suggestions: BTreeMap<String, String>,
    /// Module alters, in module order.
    pub module_alters: Vec<(String, RegistryAlter)>,
    /// Alters of the active theme chain.
    pub theme_alters: Vec<(String, RegistryAlter)>,
}

/// A built theme registry for one theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Registry {
    theme: String,
    data: PhpArray,
}

impl Registry {
    /// `Registry::build()`.
    pub fn build(input: &RegistryInput) -> Registry {
        let mut b = Builder {
            input,
            cache: PhpArray::new(),
        };
        b.cache
            .insert(PREPROCESS_INVOKES, Value::Array(PhpArray::new()));
        let global = b.collect_module_preprocess("preprocess");
        b.cache.insert(GLOBAL_PREPROCESS, Value::Array(global));
        for m in &input.modules {
            b.process_extension(&m.name, Kind::Module, &m.path, Some(&m.hooks));
        }
        for base in &input.base_themes {
            if let Some(engine) = input.engine.as_deref() {
                let found = engine_templates(&b.cache, &base.templates);
                b.process_extension(engine, Kind::BaseThemeEngine, &base.path, Some(&found));
            }
            b.process_extension_theme(base, Kind::BaseTheme);
        }
        let mut theme_name = String::new();
        if let Some(theme) = &input.theme {
            theme_name = theme.name.clone();
            if let Some(engine) = input.engine.as_deref() {
                let found = engine_templates(&b.cache, &theme.templates);
                b.process_extension(engine, Kind::ThemeEngine, &theme.path, Some(&found));
            }
            b.process_extension_theme(theme, Kind::Theme);
        }
        b.post_process_extension();
        for (_, alter) in input.module_alters.iter().chain(&input.theme_alters) {
            alter(&mut b.cache);
        }
        let keys: Vec<ArrayKey> = b.cache.iter().map(|(k, _)| k.clone()).collect();
        for k in keys {
            if let Some(Value::Array(info)) = b.cache.get_mut(k)
                && empty(info.get("preprocess functions"))
                && info.contains_key("preprocess functions")
            {
                info.remove("preprocess functions");
            }
        }
        Registry {
            theme: theme_name,
            data: b.cache,
        }
    }

    /// A registry from PHP data (`Registry::get()`).
    pub fn from_php(theme: &str, data: PhpArray) -> Registry {
        Registry {
            theme: theme.to_owned(),
            data,
        }
    }

    /// The theme name.
    pub fn theme(&self) -> &str {
        &self.theme
    }

    /// The registry as PHP returns it from `get()`.
    pub fn to_php(&self) -> &PhpArray {
        &self.data
    }

    /// `ThemeRegistry::has()`.
    pub fn has(&self, hook: &str) -> bool {
        hook != PREPROCESS_INVOKES && hook != GLOBAL_PREPROCESS && isset(&self.data, hook)
    }

    /// The typed definition of a hook.
    pub fn get(&self, hook: &str) -> Option<ThemeHook> {
        if !self.has(hook) {
            return None;
        }
        arr(&self.data, hook).map(ThemeHook::from_php)
    }

    /// `getGlobalPreprocess()`.
    pub fn global_preprocess(&self) -> Vec<String> {
        arr(&self.data, GLOBAL_PREPROCESS)
            .map(strings)
            .unwrap_or_default()
    }

    /// `getPreprocessInvokes()`: function name => (`module`|`theme`, extension, hook).
    pub fn preprocess_invoke(&self, function: &str) -> Option<PreprocessInvoke> {
        let invokes = arr(&self.data, PREPROCESS_INVOKES)?;
        let entry = arr(invokes, function)?;
        let hook = string(entry, "hook")?;
        if let Some(module) = string(entry, "module") {
            return Some(PreprocessInvoke {
                extension_type: ExtensionType::Module,
                extension: module,
                hook,
            });
        }
        string(entry, "theme").map(|theme| PreprocessInvoke {
            extension_type: ExtensionType::Theme,
            extension: theme,
            hook,
        })
    }
}

/// Module or theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionType {
    /// A module hook implementation.
    Module,
    /// A theme hook implementation.
    Theme,
}

/// How a preprocess function name maps to a hook implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreprocessInvoke {
    /// Module or theme.
    pub extension_type: ExtensionType,
    /// The module or theme name.
    pub extension: String,
    /// The hook (`preprocess_block`).
    pub hook: String,
}

/// How the variables of a hook are made.
#[derive(Debug, Clone, PartialEq)]
pub enum HookArguments {
    /// `variables`: the defaults of each variable.
    Variables(PhpArray),
    /// `render element`: the name of the variable that holds the element.
    RenderElement(String),
}

/// A typed view of one registry entry.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeHook {
    /// `variables` or `render element`.
    pub arguments: Option<HookArguments>,
    /// `template` (without `.html.twig`).
    pub template: Option<String>,
    /// `path` of the template folder.
    pub path: Option<String>,
    /// `base hook`.
    pub base_hook: Option<String>,
    /// `initial preprocess` (`Class:method`).
    pub initial_preprocess: Option<String>,
    /// `preprocess functions`, in order.
    pub preprocess_functions: Vec<String>,
    /// `type`: `module`, `theme_engine`, `base_theme_engine`, `theme`, `base_theme`.
    pub kind: String,
    /// `theme path`.
    pub theme_path: Option<String>,
    /// `deprecated` message.
    pub deprecated: Option<String>,
}

impl ThemeHook {
    /// Reads a PHP registry entry.
    pub fn from_php(info: &PhpArray) -> ThemeHook {
        let arguments = match (arr(info, "variables"), string(info, "render element")) {
            (Some(v), _) => Some(HookArguments::Variables(v.clone())),
            (None, Some(e)) => Some(HookArguments::RenderElement(e)),
            _ => None,
        };
        ThemeHook {
            arguments,
            template: string(info, "template"),
            path: string(info, "path"),
            base_hook: string(info, "base hook"),
            initial_preprocess: string(info, "initial preprocess"),
            preprocess_functions: arr(info, "preprocess functions")
                .map(strings)
                .unwrap_or_default(),
            kind: string(info, "type").unwrap_or_default(),
            theme_path: string(info, "theme path"),
            deprecated: string(info, "deprecated"),
        }
    }

    /// The template file from the Drupal root (`path/template.html.twig`).
    #[cfg(feature = "drupal-themes")]
    pub fn template_file(&self) -> Option<String> {
        let t = self.template.as_ref()?;
        Some(match &self.path {
            Some(p) => format!("{p}/{t}.html.twig"),
            None => format!("{t}.html.twig"),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Module,
    BaseThemeEngine,
    BaseTheme,
    ThemeEngine,
    Theme,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Module => "module",
            Kind::BaseThemeEngine => "base_theme_engine",
            Kind::BaseTheme => "base_theme",
            Kind::ThemeEngine => "theme_engine",
            Kind::Theme => "theme",
        }
    }

    fn is_theme(self) -> bool {
        matches!(self, Kind::Theme | Kind::BaseTheme)
    }
}

struct Builder<'a> {
    input: &'a RegistryInput,
    cache: PhpArray,
}

fn invoke_entry(kind: &str, name: &str, hook: &str) -> Value {
    let mut e = PhpArray::new();
    e.insert(kind, Value::str(name));
    e.insert("hook", Value::str(hook));
    Value::Array(e)
}

impl Builder<'_> {
    /// `collectModulePreprocess()`.
    fn collect_module_preprocess(&mut self, hook: &str) -> PhpArray {
        let mut list = PhpArray::new();
        if let Some(modules) = self.input.module_preprocess.get(hook) {
            for module in modules {
                let function = format!("{module}_{hook}");
                arr_mut(&mut self.cache, PREPROCESS_INVOKES)
                    .insert(function.as_str(), invoke_entry("module", module, hook));
                list.push(Value::str(&function));
            }
        }
        list
    }

    /// `hasThemeHookImplementation()` for the theme chain.
    fn theme_implements(&self, theme: &str, hook: &str) -> bool {
        self.input
            .base_themes
            .iter()
            .chain(self.input.theme.as_ref())
            .any(|t| t.name == theme && t.implements.iter().any(|h| h == hook))
    }

    fn theme_preprocess(&mut self, name: &str, hook: &str, list: &mut PhpArray) -> bool {
        if self.theme_implements(name, hook) {
            let function = format!("{name}_{hook}");
            arr_mut(&mut self.cache, PREPROCESS_INVOKES)
                .insert(function.as_str(), invoke_entry("theme", name, hook));
            list.push(Value::str(&function));
            return true;
        }
        false
    }

    fn process_extension_theme(&mut self, theme: &ThemeExtension, kind: Kind) {
        self.process_extension(&theme.name, kind, &theme.path, Some(&theme.hooks));
    }

    /// `processExtension()`.
    fn process_extension(&mut self, name: &str, kind: Kind, path: &str, hooks: Option<&PhpArray>) {
        let mut result = PhpArray::new();
        if let Some(hooks) = hooks.filter(|h| !h.is_empty()) {
            for (hook_key, info) in hooks.iter() {
                let hook = String::from_utf8_lossy(&hook_key.to_php_string()).into_owned();
                let mut info = match info {
                    Value::Array(a) => a.clone(),
                    _ => PhpArray::new(),
                };
                let mut r = info.clone();
                r.insert("type", Value::str(kind.as_str()));
                r.insert("theme path", Value::str(path));
                if !empty(r.get("base hook")) {
                    r.insert("incomplete preprocess functions", Value::Bool(true));
                }
                if !isset(&info, "template") {
                    let t = strtr(&hook, '_', '-');
                    info.insert("template", Value::str(&t));
                    r.insert("template", Value::str(&t));
                }
                if isset(&r, "template") && !isset(&info, "path") {
                    r.insert("path", Value::str(&format!("{path}/templates")));
                }
                if let Some(existing) = arr(&self.cache, &hook) {
                    let mut defaults = PhpArray::new();
                    for (k, v) in existing.iter() {
                        if matches!(k, ArrayKey::Str(s) if [&b"variables"[..], b"render element", b"pattern", b"base hook"].contains(&s.as_slice()))
                        {
                            defaults.insert(k.clone(), v.clone());
                        }
                    }
                    r = union(&r, &defaults);
                }
                let mut pf = match info.get("preprocess functions") {
                    Some(Value::Array(a)) => Some(a.clone()),
                    _ => None,
                };
                if pf.is_none() {
                    let mut list = PhpArray::new();
                    if kind == Kind::Module {
                        let collected =
                            self.collect_module_preprocess(&format!("preprocess_{hook}"));
                        list = array_merge(&[&list, &collected]);
                    } else {
                        self.theme_preprocess(name, "preprocess", &mut list);
                        self.theme_preprocess(name, &format!("preprocess_{hook}"), &mut list);
                    }
                    pf = Some(list);
                }
                let mut pf = pf.unwrap_or_default();
                if !empty(info.get("override preprocess functions")) {
                    r.remove("override preprocess functions");
                } else if let Some(existing) =
                    arr(&self.cache, &hook).and_then(|e| arr(e, "preprocess functions"))
                {
                    pf = array_merge(&[existing, &pf]);
                }
                r.insert("preprocess functions", Value::Array(pf));
                result.insert(hook_key.clone(), Value::Array(r));
            }
            self.cache = merge_deep(&[self.cache.clone(), result.clone()]);
        }
        if kind.is_theme() {
            let keys: Vec<ArrayKey> = self.cache.iter().map(|(k, _)| k.clone()).collect();
            for key in keys {
                let hook = String::from_utf8_lossy(&key.to_php_string()).into_owned();
                if hook == PREPROCESS_INVOKES {
                    continue;
                }
                if !empty(result.get(key.clone())) {
                    continue;
                }
                let has_pf = matches!(&self.cache.get(key.clone()), Some(Value::Array(a)) if isset(a, "preprocess functions"));
                if !has_pf && let Some(Value::Array(info)) = self.cache.get_mut(key.clone()) {
                    info.insert("preprocess functions", Value::Array(PhpArray::new()));
                }
                let mut added = PhpArray::new();
                self.theme_preprocess(name, "preprocess", &mut added);
                let specific =
                    self.theme_preprocess(name, &format!("preprocess_{hook}"), &mut added);
                if let Some(Value::Array(info)) = self.cache.get_mut(key.clone()) {
                    let pf = arr_mut(info, "preprocess functions");
                    for (_, f) in added.iter() {
                        pf.push(f.clone());
                    }
                    if specific {
                        info.insert("theme path", Value::str(path));
                    }
                }
            }
        }
    }

    /// `mergePreprocessFunctions()`.
    fn merge_preprocess_functions(&mut self, dest: &str, source: &str, parent: &PhpArray) {
        let Some(src) = arr(&self.cache, source).cloned() else {
            return;
        };
        let dest_incomplete =
            arr(&self.cache, dest).is_some_and(|d| isset(d, "incomplete preprocess functions"));
        if isset(&src, "incomplete preprocess functions") && dest_incomplete {
            return;
        }
        let mut merged = union(parent, &src);
        if let Some(parent_pf) = arr(parent, "preprocess functions") {
            let empty_pf = PhpArray::new();
            let src_pf = arr(&src, "preprocess functions").unwrap_or(&empty_pf);
            let diff = array_diff(parent_pf, src_pf);
            merged.insert(
                "preprocess functions",
                Value::Array(array_merge(&[src_pf, &diff])),
            );
        }
        if !isset(&src, "base hook") {
            merged.insert("base hook", Value::str(source));
        }
        self.cache.insert(dest, Value::Array(merged));
    }

    /// `completeSuggestion()`.
    fn complete_suggestion(&mut self, hook: &str) {
        let mut previous = hook.to_owned();
        let mut incomplete_previous = PhpArray::new();
        loop {
            let entry = arr(&self.cache, &previous);
            let go_on = entry.is_none_or(|e| isset(e, "incomplete preprocess functions"));
            let pos = previous.rfind("__").filter(|p| *p > 0);
            let (true, Some(pos)) = (go_on, pos) else {
                break;
            };
            if let Some(e) = arr(&self.cache, &previous)
                && incomplete_previous.is_empty()
                && isset(e, "incomplete preprocess functions")
            {
                incomplete_previous = e.clone();
                incomplete_previous.remove("incomplete preprocess functions");
            }
            previous.truncate(pos);
            let parent = incomplete_previous.clone();
            self.merge_preprocess_functions(hook, &previous, &parent);
        }
        if let Some(entry) = arr(&self.cache, hook).cloned()
            && let Some(base) = string(&entry, "base hook")
        {
            self.merge_preprocess_functions(hook, &base, &entry);
        }
    }

    /// `postProcessExtension()`.
    fn post_process_extension(&mut self) {
        let mut prefixes: Vec<String> = self.input.module_list.clone();
        for base in &self.input.base_themes {
            prefixes.push(base.name.clone());
        }
        if let Some(t) = &self.input.theme {
            prefixes.push(t.name.clone());
        }
        let mut levels: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
        let mut invokes: BTreeMap<String, Value> = BTreeMap::new();
        for prefix in &prefixes {
            let first = prefix.split('_').next().unwrap_or(prefix);
            let Some((_, candidates)) = self
                .input
                .suggestion_candidates
                .iter()
                .find(|(f, _)| f == first)
            else {
                continue;
            };
            for candidate in candidates {
                let Some(rest) = candidate.strip_prefix(&format!("{prefix}_preprocess_")) else {
                    continue;
                };
                let Some(i) = rest.find("__").filter(|i| *i > 0) else {
                    continue;
                };
                let base = &rest[..i];
                if !isset(&self.cache, base) {
                    continue;
                }
                let level = rest.matches("__").count();
                let list = levels.entry(level).or_default();
                if let Some(slot) = list.iter_mut().find(|(c, _)| c == candidate) {
                    slot.1 = rest.to_owned();
                } else {
                    list.push((candidate.clone(), rest.to_owned()));
                }
                if let Some(kind) = self.input.preprocess_for_suggestions.get(candidate) {
                    let mut e = PhpArray::new();
                    e.insert(kind.as_str(), Value::str(prefix));
                    e.insert("hook", Value::str(&format!("preprocess_{rest}")));
                    invokes.insert(candidate.clone(), Value::Array(e));
                }
            }
        }
        for (_, items) in levels {
            for (preprocessor, hook) in items {
                let existing_pf = arr(&self.cache, &hook)
                    .and_then(|e| arr(e, "preprocess functions"))
                    .cloned();
                if let Some(pf) = existing_pf {
                    if !in_array(&preprocessor, &pf) {
                        if let Some(Value::Array(info)) = self.cache.get_mut(hook.as_str()) {
                            arr_mut(info, "preprocess functions").push(Value::str(&preprocessor));
                        }
                        if let Some(inv) = invokes.get(&preprocessor) {
                            arr_mut(&mut self.cache, PREPROCESS_INVOKES)
                                .insert(preprocessor.as_str(), inv.clone());
                        }
                    }
                } else if !isset(&self.cache, &hook) && hook.find("__").is_some_and(|p| p > 0) {
                    self.complete_suggestion(&hook);
                    let info = arr_mut(&mut self.cache, &hook);
                    arr_mut(info, "preprocess functions").push(Value::str(&preprocessor));
                    if let Some(inv) = invokes.get(&preprocessor) {
                        arr_mut(&mut self.cache, PREPROCESS_INVOKES)
                            .insert(preprocessor.as_str(), inv.clone());
                    }
                }
            }
        }
        let keys: Vec<ArrayKey> = self.cache.iter().map(|(k, _)| k.clone()).collect();
        for key in keys {
            let hook = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            if hook == PREPROCESS_INVOKES {
                continue;
            }
            let incomplete = matches!(self.cache.get(key.clone()), Some(Value::Array(a)) if isset(a, "incomplete preprocess functions"));
            if incomplete {
                self.complete_suggestion(&hook);
                if let Some(Value::Array(info)) = self.cache.get_mut(key.clone()) {
                    info.remove("incomplete preprocess functions");
                }
            }
            if let Some(Value::Array(info)) = self.cache.get_mut(key.clone()) {
                if info.contains_key("preprocess functions")
                    && empty(info.get("preprocess functions"))
                    && isset(info, "preprocess functions")
                {
                    info.remove("preprocess functions");
                }
                if let Some(Value::Array(pf)) = info.get("preprocess functions") {
                    let unique = array_unique(pf);
                    info.insert("preprocess functions", Value::Array(unique));
                }
            }
        }
    }
}

/// The theme engine's templates of a theme (`drupal_find_theme_templates()`
/// with `.html.twig`). A Rupal theme has none (its Jinja2 templates are found
/// by `rupal_template`); without the `drupal-themes` feature no theme has
/// Twig files.
fn engine_templates(cache: &PhpArray, templates: &[TemplateFile]) -> PhpArray {
    #[cfg(feature = "drupal-themes")]
    if !templates.is_empty() {
        return find_theme_templates(cache, ".html.twig", templates, &[]);
    }
    let _ = (cache, templates);
    PhpArray::new()
}

/// The `*.html.twig` files under `root/theme_path`, recursively, in
/// directory order (`FileSystem::scanDirectory()` does not sort).
/// URIs are relative to `root`.
#[cfg(feature = "drupal-themes")]
pub fn discover_templates(root: &std::path::Path, theme_path: &str) -> Vec<TemplateFile> {
    fn walk(root: &std::path::Path, dir: &str, out: &mut Vec<TemplateFile>) {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // scanDirectory() skips "." entries and the "nomask" folders.
            if name.starts_with('.') || ["CVS", "node_modules"].contains(&name.as_str()) {
                continue;
            }
            let uri = format!("{dir}/{name}");
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(root, &uri, out);
            } else if name.ends_with(".html.twig") {
                out.push(TemplateFile {
                    filename: name,
                    uri,
                });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, theme_path.trim_end_matches('/'), &mut out);
    out
}

/// `drupal_find_theme_templates($cache, $extension, $path)` on a list of
/// files of the theme folder (scan order). `subtheme_paths` are the paths of
/// the sub-themes of the theme (their templates are skipped).
pub fn find_theme_templates(
    cache: &PhpArray,
    extension: &str,
    templates: &[TemplateFile],
    subtheme_paths: &[String],
) -> PhpArray {
    let mut implementations = PhpArray::new();
    // scanDirectory(['key' => 'filename']): a later file with the same name
    // replaces the earlier one in place.
    let mut files: Vec<(String, String)> = Vec::new();
    for t in templates {
        if !t.filename.ends_with(extension) {
            continue;
        }
        if let Some(slot) = files.iter_mut().find(|(f, _)| *f == t.filename) {
            slot.1 = t.uri.clone();
        } else {
            files.push((t.filename.clone(), t.uri.clone()));
        }
    }
    let dirname = |uri: &str| -> String {
        match uri.rfind('/') {
            Some(i) => uri[..i].to_owned(),
            None => ".".to_owned(),
        }
    };
    let found = |template: &str, uri: &str| -> Value {
        let mut e = PhpArray::new();
        e.insert("template", Value::str(template));
        e.insert("path", Value::str(&dirname(uri)));
        Value::Array(e)
    };
    for (filename, uri) in &files {
        let mut stripped = uri.clone();
        for p in subtheme_paths {
            stripped = stripped.replace(p.as_str(), "");
        }
        if !uri.starts_with(&stripped) {
            continue;
        }
        let template = filename.replace(extension, "");
        let hook = strtr(&template, '-', '_');
        if isset(cache, &hook) {
            implementations.insert(hook.as_str(), found(&template, uri));
        }
        for (key, info) in cache.iter() {
            if let Value::Array(info) = info
                && string(info, "template").as_deref() == Some(template.as_str())
            {
                implementations.insert(key.clone(), found(&template, uri));
            }
        }
    }
    for (key, info) in cache.iter() {
        let Value::Array(info) = info else {
            continue;
        };
        let hook = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        let pattern = string(info, "pattern").unwrap_or_else(|| format!("{hook}__"));
        if isset(info, "base hook") || empty(Some(&Value::str(&pattern))) {
            continue;
        }
        let pattern = strtr(&pattern, '_', '-');
        for (filename, uri) in &files {
            if !filename.starts_with(&pattern) {
                continue;
            }
            let file = filename.replace(extension, "");
            let arg_name = if isset(info, "variables") {
                "variables"
            } else {
                "render element"
            };
            let mut e = PhpArray::new();
            e.insert("template", Value::str(&file));
            e.insert("path", Value::str(&dirname(uri)));
            e.insert(arg_name, info.get(arg_name).cloned().unwrap_or(Value::Null));
            e.insert("base hook", Value::str(&hook));
            implementations.insert(strtr(&file, '-', '_').as_str(), Value::Array(e));
        }
    }
    implementations
}

/// `hook_theme_registry_alter()` of core extensions that the reference
/// site enables (ported here until their module crates exist).
pub mod core_alters {
    #[cfg(feature = "drupal-themes")]
    use super::isset;
    use super::{PhpArray, Value, arr_mut};
    use crate::php::{arr, empty, to_string};

    /// `LayoutBuilderHooks::themeRegistryAlter()`.
    pub fn layout_builder(registry: &mut PhpArray) {
        let has = arr(registry, "language_content_settings_table")
            .is_some_and(|e| !empty(e.get("preprocess functions")));
        if !has {
            return;
        }
        let entry = arr_mut(registry, "language_content_settings_table");
        let pf = arr_mut(entry, "preprocess functions");
        let name = "layout_builder_preprocess_language_content_settings_table";
        let key = pf
            .iter()
            .find(|(_, v)| to_string(v) == name)
            .map(|(k, _)| k.clone());
        if let Some(k) = key {
            pf.remove(k);
            pf.push(Value::str(name));
        }
    }

    /// `default_admin` `ThemeHooks::themeRegistryAlter()`.
    pub fn default_admin(registry: &mut PhpArray) {
        if arr(registry, "admin_block_content").is_some_and(|e| !e.is_empty()) {
            let e = arr_mut(registry, "admin_block_content");
            arr_mut(e, "variables").insert("attributes", Value::Array(PhpArray::new()));
        }
        if arr(registry, "text_format_wrapper").is_some_and(|e| !e.is_empty()) {
            let e = arr_mut(registry, "text_format_wrapper");
            arr_mut(e, "variables").insert("disabled", Value::Bool(false));
        }
        #[cfg(feature = "drupal-themes")]
        for item in ["toolbar", "menu__toolbar"] {
            if isset(registry, item) {
                arr_mut(registry, item).insert(
                    "path",
                    Value::str("core/themes/default_admin/templates/navigation"),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(feature = "drupal-themes"), allow(dead_code))]
    fn theme(name: &str, files: &[&str], implements: &[&str]) -> ThemeExtension {
        let path = format!("themes/{name}");
        ThemeExtension {
            name: name.into(),
            path: path.clone(),
            hooks: PhpArray::new(),
            implements: implements.iter().map(|s| (*s).to_owned()).collect(),
            templates: files
                .iter()
                .map(|f| TemplateFile {
                    filename: (*f).to_owned(),
                    uri: format!("{path}/templates/{f}"),
                })
                .collect(),
        }
    }

    /// A sub-theme overrides a template of its base theme; a suggestion
    /// template of the base theme stays; preprocess functions of the base
    /// theme come before those of the sub-theme.
    #[test]
    #[cfg(feature = "drupal-themes")]
    fn base_theme_chain() {
        let mut vars = PhpArray::new();
        vars.insert("x", Value::Null);
        let mut info = PhpArray::new();
        info.insert("variables", Value::Array(vars));
        let mut module_hooks = PhpArray::new();
        module_hooks.insert("thing", Value::Array(info));
        let input = RegistryInput {
            module_list: vec!["m".into()],
            modules: vec![ExtensionHooks {
                name: "m".into(),
                path: "modules/m".into(),
                hooks: module_hooks,
            }],
            engine: Some("twig".into()),
            base_themes: vec![theme(
                "base",
                &["thing.html.twig", "thing--a.html.twig"],
                &["preprocess_thing"],
            )],
            theme: Some(theme("sub", &["thing.html.twig"], &["preprocess_thing"])),
            ..RegistryInput::default()
        };
        let r = Registry::build(&input);
        let thing = r.get("thing").unwrap_or_else(|| unreachable!());
        assert_eq!(thing.path.as_deref(), Some("themes/sub/templates"));
        assert_eq!(thing.kind, "theme_engine");
        assert_eq!(
            thing.preprocess_functions,
            vec!["base_preprocess_thing", "sub_preprocess_thing"]
        );
        let a = r.get("thing__a").unwrap_or_else(|| unreachable!());
        assert_eq!(a.base_hook.as_deref(), Some("thing"));
        assert_eq!(a.path.as_deref(), Some("themes/base/templates"));
        assert_eq!(
            a.preprocess_functions,
            vec!["base_preprocess_thing", "sub_preprocess_thing"]
        );
    }
}
