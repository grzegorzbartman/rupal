//! Single-directory components (SDC) in templates:
//! the `provider:component` template names of `ComponentLoader`, the code
//! that `ComponentNodeVisitor` adds at the start of a component template
//! (`attach_library()`, `add_component_context()`), and the `icon()`
//! function of `IconsTwigExtension`.

use std::sync::Arc;

use minijinja::value::{Value, ValueKind};

use crate::attribute::Attribute;
use crate::php;

/// The template of one component, found by its ID (`ComponentPluginManager::find()`
/// with the theme negotiation of `ComponentNegotiator`).
#[derive(Debug, Clone)]
pub struct ComponentTemplate {
    /// The plugin ID that the template is compiled for (`provider:name`):
    /// `data-component-id`.
    pub id: String,
    /// `Component::getLibraryName()`: `core/components.provider--name`.
    pub library: String,
    /// The Twig source of `<name>.twig`.
    pub source: String,
    /// `ComponentMetadata::normalize()` (`path`, `machineName`, `status`,
    /// `name`, `group`, `variants`): the `componentMetadata` variable.
    pub metadata: Value,
}

/// Finds the component template of a name (`provider:name`), or `None`.
pub type ComponentLoader = dyn Fn(&str) -> Option<ComponentTemplate> + Send + Sync;

/// `ComponentNodeVisitor::getComponent()`: the template name is a component
/// ID (`/^[a-z]([a-zA-Z0-9_-]*[a-zA-Z0-9])*:[a-z]([a-zA-Z0-9_-]*[a-zA-Z0-9])*$/`).
pub fn is_component_id(name: &str) -> bool {
    let Some((provider, machine)) = name.split_once(':') else {
        return false;
    };
    let part = |s: &str| {
        let b = s.as_bytes();
        !b.is_empty()
            && b[0].is_ascii_lowercase()
            && b.iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
            && b.last().is_some_and(u8::is_ascii_alphanumeric)
    };
    part(provider) && part(machine)
}

/// The MiniJinja code that runs first in a component template (the
/// `display_start` nodes of `ComponentNodeVisitor`, without the debug
/// comments and the prop validation): the component library, then
/// `add_component_context()`.
pub(crate) fn prologue(c: &ComponentTemplate) -> String {
    let id = quote(&c.id);
    format!(
        "{{{{ attach_library({}) }}}}{{% set attributes = __component_attributes(attributes, {id}, variant) %}}{{% set componentMetadata = __component_metadata({id}) %}}",
        quote(&c.library)
    )
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// `ComponentsTwigExtension::mergeAdditionalRenderContext()` for
/// `attributes`: `data-component-id` (and `data-component-variant` for a
/// non-empty variant) on a new `Attribute`, merged into an `Attribute` (the
/// same object: PHP objects are handles), any other value unchanged.
pub(crate) fn component_attributes(attributes: &Value, id: &str, variant: &Value) -> Value {
    let mut extra: Vec<(String, Value)> = vec![("data-component-id".into(), Value::from(id))];
    if php::truthy(variant) {
        extra.push(("data-component-variant".into(), variant.clone()));
    }
    match attributes.kind() {
        ValueKind::Undefined | ValueKind::None => {
            Value::from_object(Attribute::from_value(&Value::from_pairs(extra)))
        }
        _ => {
            if let Some(a) = attributes.downcast_object_ref::<Attribute>() {
                let other = Attribute::from_value(&Value::from_pairs(extra));
                a.merge(&other);
            }
            attributes.clone()
        }
    }
}

/// `IconsTwigExtension::getIconRenderable()`: the `#type icon` render array,
/// an empty array without a pack or icon ID.
pub(crate) fn icon_renderable(pack_id: &Value, icon_id: &Value, settings: Option<Value>) -> Value {
    let empty = |v: &Value| v.is_undefined() || v.is_none() || php::to_string(v).is_empty();
    if empty(pack_id) || empty(icon_id) {
        return Value::from_pairs(Vec::<(String, Value)>::new());
    }
    let settings = match settings {
        Some(s) if !s.is_undefined() && !s.is_none() => s,
        _ => Value::from_pairs(Vec::<(String, Value)>::new()),
    };
    Value::from_pairs(vec![
        ("#type".to_owned(), Value::from("icon")),
        ("#pack_id".to_owned(), Value::from(php::to_string(pack_id))),
        ("#icon_id".to_owned(), Value::from(php::to_string(icon_id))),
        ("#settings".to_owned(), settings),
    ])
}

/// The registered component loader of an engine (set after the engine is
/// made, read by its template loader).
pub(crate) type ComponentSlot = Arc<std::sync::RwLock<Option<Arc<ComponentLoader>>>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_ids() {
        for ok in [
            "navigation:toolbar-button",
            "umami:badge",
            "a:b",
            "sdc_test:my-cta",
        ] {
            assert!(is_component_id(ok), "{ok}");
        }
        for bad in [
            "node.html.twig",
            "@navigation/x.twig",
            "a:",
            ":b",
            "A:b",
            "a:b-",
            "core/x:y",
            "a:b:c",
        ] {
            assert!(!is_component_id(bad), "{bad}");
        }
    }
}
