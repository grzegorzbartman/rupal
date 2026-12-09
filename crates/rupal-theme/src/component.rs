//! Single-directory components: discovery of
//! `<extension>/components/**/<name>.component.yml`
//! (`ComponentPluginManager`), the theme negotiation of `replaces`
//! (`ComponentNegotiator`), the component templates for rupal-twig's
//! `provider:name` loader (`ComponentLoader`), and the `component` render
//! element (`ComponentElement::preRenderComponent()`).
//!
//! Not ported: prop and slot validation (`ComponentValidator`, PHP runs it
//! only with assertions on), `#propsAlter`/`#slotsAlter` callbacks, the
//! debug comments of `ComponentNodeVisitor`.

#[cfg(feature = "drupal-themes")]
use std::path::{Path, PathBuf};

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::{Element, RenderError};

use crate::values::{attribute_array, attribute_value, is_attribute};

/// The kind of extension that provides a component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionType {
    /// A module.
    Module,
    /// A theme.
    Theme,
}

/// One component definition (`ComponentPluginManager::alterDefinition()`).
#[derive(Debug, Clone)]
pub struct ComponentDefinition {
    /// `provider:machine_name`.
    pub id: String,
    /// The module or theme.
    pub provider: String,
    /// Module or theme.
    pub extension_type: ExtensionType,
    /// The component folder, relative to the Drupal root.
    pub path: String,
    /// The machine name (the part after `:`).
    pub machine_name: String,
    /// The `*.component.yml` data.
    pub definition: PhpArray,
}

impl ComponentDefinition {
    /// `Component::getLibraryName()`.
    #[cfg(feature = "drupal-themes")]
    pub fn library_name(&self) -> String {
        format!("core/components.{}", self.id.replace(':', "--"))
    }

    /// `replaces` of the definition.
    pub fn replaces(&self) -> Option<String> {
        match self.definition.get("replaces") {
            Some(Value::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        }
    }

    /// `ComponentMetadata::normalize()`.
    pub fn metadata(&self) -> PhpArray {
        let get = |k: &str| match self.definition.get(k) {
            Some(Value::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        };
        let mut m = PhpArray::new();
        m.insert("path", Value::str(&self.path));
        m.insert("machineName", Value::str(&self.machine_name));
        let status = get("status")
            .filter(|s| ["experimental", "stable", "deprecated", "obsolete"].contains(&s.as_str()))
            .unwrap_or_else(|| "stable".into());
        m.insert("status", Value::str(&status));
        let name = get("name").unwrap_or_else(|| title_case(&self.machine_name));
        m.insert("name", Value::str(&name));
        m.insert(
            "group",
            Value::str(&get("group").unwrap_or_else(|| "All Components".into())),
        );
        m.insert(
            "variants",
            self.definition
                .get("variants")
                .cloned()
                .unwrap_or_else(|| Value::Array(PhpArray::new())),
        );
        m
    }
}

/// `mb_convert_case($s, MB_CASE_TITLE)`: the first letter of each word upper
/// case, the others lower case (a word starts after a non-letter).
fn title_case(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if c.is_alphanumeric() || c == '\'' {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

/// The components of the enabled modules and the installed themes, for one
/// active theme (`ComponentPluginManager` + `ComponentNegotiator`).
///
/// Their templates are Twig files of the Drupal root: a site on a Rupal
/// theme has no components ([`ComponentRegistry::default`]); with the
/// `drupal-themes` feature [`ComponentRegistry::discover`] finds the
/// components of a Drupal theme's site.
#[derive(Debug, Clone, Default)]
pub struct ComponentRegistry {
    #[cfg(feature = "drupal-themes")]
    root: PathBuf,
    definitions: Vec<ComponentDefinition>,
    /// The active theme, then its base themes (negotiation order).
    themes: Vec<String>,
}

impl ComponentRegistry {
    /// The declared components of `modules` and
    /// `themes` (name, path relative to `root`). A component without a
    /// `<name>.twig` template below `root` is skipped (PHP fails the
    /// definition).
    #[cfg(feature = "drupal-themes")]
    pub fn discover(
        root: &Path,
        modules: &[(String, String)],
        themes: &[(String, String)],
    ) -> Self {
        let mut definitions = Vec::new();
        let providers = modules
            .iter()
            .map(|m| (m, ExtensionType::Module))
            .chain(themes.iter().map(|t| (t, ExtensionType::Theme)));
        for ((name, path), extension_type) in providers {
            let declared = rupal_extension::find(name).map_or(&[][..], |e| e.components);
            for c in declared {
                let machine = c.name;
                let dir = root.join(path).join(c.dir);
                if !dir.join(format!("{machine}.twig")).is_file() {
                    continue;
                }
                let rel = format!("{path}/{}", c.dir);
                let definition = rupal_extension::val::to_array(c.def);
                definitions.push(ComponentDefinition {
                    id: format!("{name}:{machine}"),
                    provider: name.clone(),
                    extension_type,
                    path: rel,
                    machine_name: machine.to_owned(),
                    definition,
                });
            }
        }
        Self {
            root: root.to_path_buf(),
            definitions,
            themes: Vec::new(),
        }
    }

    /// Sets the active theme and its base themes (root last), for the
    /// negotiation of `replaces`.
    #[must_use]
    pub fn with_active_theme(mut self, theme: &str, base_themes: &[String]) -> Self {
        self.themes = std::iter::once(theme.to_owned())
            .chain(base_themes.iter().cloned())
            .collect();
        self
    }

    /// All definitions.
    pub fn definitions(&self) -> &[ComponentDefinition] {
        &self.definitions
    }

    /// `ComponentPluginManager::find()`: the component that replaces `id`
    /// in the active theme (or its base themes), else in a module, else `id`.
    pub fn find(&self, id: &str) -> Option<&ComponentDefinition> {
        let candidates: Vec<&ComponentDefinition> = self
            .definitions
            .iter()
            .filter(|d| d.replaces().as_deref() == Some(id))
            .collect();
        let by_theme = self.themes.iter().find_map(|t| {
            candidates
                .iter()
                .find(|d| d.extension_type == ExtensionType::Theme && d.provider == *t)
        });
        let negotiated = by_theme.or_else(|| {
            candidates
                .iter()
                .find(|d| d.extension_type == ExtensionType::Module)
        });
        match negotiated {
            Some(d) => Some(d),
            None => self.definitions.iter().find(|d| d.id == id),
        }
    }

    /// The template of a component for rupal-twig's loader (a Twig file of
    /// the Drupal root: the legacy Drupal-theme path).
    #[cfg(not(feature = "drupal-themes"))]
    pub fn template(&self, id: &str) -> Option<rupal_twig::ComponentTemplate> {
        let _ = self.find(id)?;
        None
    }

    /// The template of a component for rupal-twig's loader.
    #[cfg(feature = "drupal-themes")]
    pub fn template(&self, id: &str) -> Option<rupal_twig::ComponentTemplate> {
        let d = self.find(id)?;
        let source = std::fs::read_to_string(
            self.root
                .join(&d.path)
                .join(format!("{}.twig", d.machine_name)),
        )
        .ok()?;
        let metadata = crate::values::Converter::new(std::sync::Arc::new(|_| None))
            .convert(&Value::Array(d.metadata()));
        Some(rupal_twig::ComponentTemplate {
            id: d.id.clone(),
            library: d.library_name(),
            source,
            metadata,
        })
    }
}

/// `Element::isRenderArray()`: an array with a `#` key (or an empty one).
fn is_render_array(v: &Value) -> bool {
    match v {
        Value::Array(a) => {
            a.is_empty()
                || a.iter().any(|(k, _)| match k {
                    ArrayKey::Str(s) => s.first() == Some(&b'#'),
                    ArrayKey::Int(_) => false,
                })
        }
        _ => false,
    }
}

/// `mergeElementAttributesToPropAttributes()`: `#attributes` merged with
/// the `attributes` prop (props win), always an `Attribute` object.
fn merge_attributes(el: &Element, props: &mut PhpArray) {
    let prop = props.get("attributes").cloned();
    let prop_attrs = match &prop {
        Some(v) if is_attribute(v) => attribute_array(v).unwrap_or_default(),
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let element_attrs = el
        .attributes
        .clone()
        .or_else(|| match el.props.get("#attributes") {
            Some(v) => attribute_array(v),
            None => None,
        });
    let merged = match element_attrs {
        None => prop_attrs,
        // Attribute::merge(): NestedArray::mergeDeep() of the two arrays.
        Some(e) => rupal_component::nested_array::merge_deep(&[e, prop_attrs]),
    };
    props.insert("attributes", attribute_value(merged));
}

fn scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(rupal_php_compat::float_to_string(*f)),
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        _ => None,
    }
}

/// `ComponentElement::preRenderComponent()`: the props, the slots (from
/// `#slots` and the children), and an `inline-template` child that embeds
/// the component.
///
/// # Errors
///
/// `#propsAlter`/`#slotsAlter` callbacks (not ported), and a slot that is
/// neither a scalar nor a render array (`InvalidComponentDataException`).
pub fn pre_render_component(mut el: Element) -> Result<Element, RenderError> {
    let id = el
        .props
        .get("#component")
        .and_then(scalar_string)
        .unwrap_or_default();
    let mut props = match el.props.get("#props") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    merge_attributes(&el, &mut props);
    if let Some(variant) = el.props.get("#variant").cloned()
        && props
            .get("variant")
            .is_none_or(|v| matches!(v, Value::Null))
    {
        props.insert("variant", variant);
    }
    for key in ["#propsAlter", "#slotsAlter"] {
        if matches!(el.props.get(key), Some(Value::Array(a)) if !a.is_empty()) {
            return Err(RenderError::Theme(format!(
                "component {id}: {key} callbacks are not ported"
            )));
        }
    }
    let mut slots = match el.props.get("#slots") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    // Children are slots.
    for key in el.child_keys(true) {
        if let Some(pos) = el.children.iter().position(|(k, _)| *k == key) {
            let (k, child) = el.children.remove(pos);
            slots.insert(k, Value::Array(child.to_php()));
        }
    }
    if let Some(name) = el.props.get("#name").cloned()
        && !matches!(name, Value::Null)
        && scalar_string(&name).is_some_and(|s| !s.is_empty() && s != "0")
    {
        let required = el
            .props
            .get("#required")
            .cloned()
            .unwrap_or(Value::Bool(false));
        let mut value = PhpArray::new();
        value.insert("name", name);
        value.insert("required", required);
        let mut form_state = match props.get("form_state") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        form_state.insert("value", Value::Array(value));
        props.insert("form_state", Value::Array(form_state));
    }
    let mut template = format!(
        "{{# This template was dynamically generated by single-directory components #}}\n{{% embed '{id}' %}}\n"
    );
    for (key, value) in slots.iter() {
        let name = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        let value = match scalar_string(value) {
            Some(s) if !matches!(value, Value::Array(_)) => {
                let mut a = PhpArray::new();
                a.insert("#plain_text", Value::str(&s));
                Value::Array(a)
            }
            _ => value.clone(),
        };
        if !is_render_array(&value) {
            return Err(RenderError::Theme(format!(
                "Unable to render component \"{id}\". A render array or a scalar is expected for the slot \"{name}\" when using the render element with the \"#slots\" property"
            )));
        }
        props.insert(key.clone(), value);
        template.push_str(&format!(
            "  {{% block {name} %}}\n    {{{{ {name} }}}}\n  {{% endblock %}}\n"
        ));
    }
    template.push_str("{% endembed %}\n");
    let mut inline = PhpArray::new();
    inline.insert("#type", Value::str("inline_template"));
    inline.insert("#template", Value::str(&template));
    inline.insert("#context", Value::Array(props));
    el.set_child("inline-template", Element::from_php(&inline)?);
    Ok(el)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_case_like_mb_convert_case() {
        assert_eq!(title_case("toolbar-button"), "Toolbar-Button");
        assert_eq!(title_case("badge"), "Badge");
        assert_eq!(title_case("my_cta"), "My_Cta");
    }
}
