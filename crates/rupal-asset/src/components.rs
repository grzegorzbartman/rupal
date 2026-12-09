//! Libraries of single-directory components (SDC): `core/components.*`
//! (`ComponentPluginManager::libraryFromDefinition()`,
//! `LibraryDiscoveryParser::librariesForComponents()`).

use std::path::Path;

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::extension::ExtensionList;

/// One discovered component.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Plugin ID `provider:machine_name`.
    pub id: String,
    /// The module or theme that provides it.
    pub provider: String,
    /// The component folder, relative to the app root.
    pub path: String,
    /// The library definition (empty: no CSS, JS or overrides).
    pub library: PhpArray,
}

impl Component {
    /// `Component::getLibraryName()`: `core/components.<provider>--<name>`.
    pub fn library_name(&self) -> String {
        format!("core/components.{}", self.id.replace(':', "--"))
    }
}

/// `makePathRelativeToLibraryRoot()`: core is the library provider, so the
/// path starts with `../`.
fn relative_to_library_root(path: &str) -> String {
    format!("../{path}")
}

fn is_external(path: &str) -> bool {
    // UrlHelper::isExternal(): a scheme or a protocol-relative URL.
    rupal_component::url_helper::is_external(
        path,
        &rupal_component::url_helper::AllowedProtocols::default(),
    )
}

/// `translateLibraryPaths()`: paths in `libraryOverrides` are relative to
/// the component folder.
fn translate_library_paths(overrides: &PhpArray, dir: &str) -> PhpArray {
    let mut out = overrides.clone();
    for k in ["css", "js", "fonts"] {
        out.remove(k);
    }
    let fix = |name: &ArrayKey| -> ArrayKey {
        let n = match name {
            ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
            ArrayKey::Int(i) => i.to_string(),
        };
        if is_external(&n) {
            name.clone()
        } else {
            ArrayKey::php(relative_to_library_root(&format!("{dir}/{n}")).as_bytes())
        }
    };
    if let Some(Value::Array(css)) = overrides.get("css") {
        let mut new_css = PhpArray::new();
        for (group, files) in css.iter() {
            let mut g = PhpArray::new();
            if let Value::Array(files) = files {
                for (name, options) in files.iter() {
                    g.insert(fix(name), options.clone());
                }
            }
            new_css.insert(group.clone(), Value::Array(g));
        }
        if !new_css.is_empty() {
            out.insert("css", Value::Array(new_css));
        }
    }
    for k in ["js", "fonts"] {
        if let Some(Value::Array(files)) = overrides.get(k) {
            let mut list = PhpArray::new();
            for (name, options) in files.iter() {
                list.insert(fix(name), options.clone());
            }
            if !list.is_empty() {
                out.insert(k, Value::Array(list));
            }
        }
    }
    out
}

/// `libraryFromDefinition()`.
fn library_from_definition(
    app_root: &Path,
    dir: &str,
    machine_name: &str,
    definition: &PhpArray,
) -> PhpArray {
    let mut library = PhpArray::new();
    let css = format!("{dir}/{machine_name}.css");
    if app_root.join(&css).is_file() {
        let mut files = PhpArray::new();
        files.insert(
            ArrayKey::php(relative_to_library_root(&css).as_bytes()),
            Value::Array(PhpArray::new()),
        );
        let mut groups = PhpArray::new();
        groups.insert("component", Value::Array(files));
        library.insert("css", Value::Array(groups));
    }
    let js = format!("{dir}/{machine_name}.js");
    if app_root.join(&js).is_file() {
        let mut files = PhpArray::new();
        files.insert(
            ArrayKey::php(relative_to_library_root(&js).as_bytes()),
            Value::Array(PhpArray::new()),
        );
        library.insert("js", Value::Array(files));
    }
    if let Some(Value::Array(overrides)) = definition.get("libraryOverrides")
        && !overrides.is_empty()
    {
        let overrides = translate_library_paths(overrides, dir);
        library = crate::theme::array_merge(&library, &overrides);
        let mut deps: Vec<Value> = match library.get("dependencies") {
            Some(Value::Array(d)) => d.iter().map(|(_, v)| v.clone()).collect(),
            _ => Vec::new(),
        };
        deps.push(Value::str("core/drupal"));
        // array_unique() keeps the first occurrence and its key.
        let mut unique = PhpArray::new();
        for (i, d) in deps.iter().enumerate() {
            if !unique.iter().any(|(_, v)| v == d) {
                unique.insert(ArrayKey::Int(i as i64), d.clone());
            }
        }
        library.insert("dependencies", Value::Array(unique));
    }
    library
}

/// The declared components of the enabled modules and the installed themes
/// (PHP: `<extension>/components/**/*.component.yml`),
/// sorted as
/// `ComponentPluginManager::getAllComponents()` returns them: by module
/// weight (themes: -999), then provider name. Inside a provider the order is
/// the declaration order: the directory order of the reference site's file
/// system, as PHP read it (not sorted); it decides the order of the
/// `core/components.all` dependencies.
pub fn discover_components(app_root: &Path, extensions: &ExtensionList) -> Vec<Component> {
    let mut found: Vec<(i64, Component)> = Vec::new();
    let providers = extensions
        .modules()
        .map(|m| (m, m.weight))
        .chain(extensions.installed_themes().map(|t| (t, -999)));
    for (ext, weight) in providers {
        let declared = rupal_extension::find(&ext.name).map_or(&[][..], |e| e.components);
        for c in declared {
            let name = c.name;
            let dir = format!("{}/{}", ext.path, c.dir);
            let definition = rupal_extension::val::to_array(c.def);
            let library = library_from_definition(app_root, &dir, name, &definition);
            found.push((
                weight,
                Component {
                    id: format!("{}:{name}", ext.name),
                    provider: ext.name.clone(),
                    path: dir,
                    library,
                },
            ));
        }
    }
    // Stable sort: discovery order is kept inside a provider.
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.provider.cmp(&b.1.provider)));
    found.into_iter().map(|(_, c)| c).collect()
}

/// `librariesForComponents()`: one library per component with assets, and
/// `components.all` that depends on all of them.
pub(crate) fn components_libraries(components: &[Component]) -> PhpArray {
    let mut libraries = PhpArray::new();
    for c in components {
        if c.library.is_empty() {
            continue;
        }
        let name = c.library_name();
        let id = name.split_once('/').map_or(name.as_str(), |(_, n)| n);
        libraries.insert(
            ArrayKey::php(id.as_bytes()),
            Value::Array(c.library.clone()),
        );
    }
    let mut all = PhpArray::new();
    let mut deps = PhpArray::new();
    for c in components {
        deps.push(Value::str(&c.library_name()));
    }
    all.insert("dependencies", Value::Array(deps));
    libraries.insert("components.all", Value::Array(all));
    libraries
}
