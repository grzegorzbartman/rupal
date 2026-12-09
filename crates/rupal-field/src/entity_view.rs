//! Entity view displays and field rendering: `EntityViewDisplay::
//! collectRenderDisplays()` with the runtime defaults of
//! `EntityDisplayBase::init()`, and `FormatterBase::view()` (the
//! `#theme => field` wrapper of the formatter output).
//! `docs/guides/modules/node.md`.
//!
//! The entity view builders (node, taxonomy term, user) live in the module
//! crates; they use [`collect_render_display`] and [`field_view`].

use rupal_php_compat::{PhpArray, Value};

use crate::definitions::array_union;
use crate::formatter::{FormatterContext, FormatterError, settings, view_elements};

/// One component of a view display (`content.<name>` of the config).
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayComponent {
    /// The field or extra field name.
    pub name: String,
    /// The formatter plugin ID (`type`); `None` for extra fields (`links`).
    pub formatter: Option<String>,
    /// `label` (`above`, `inline`, `hidden`, `visually_hidden`).
    pub label: String,
    /// The formatter settings with the defaults (`getSettings()`).
    pub settings: PhpArray,
    /// `third_party_settings`.
    pub third_party_settings: PhpArray,
    /// `weight` (an integer or a float in config).
    pub weight: Value,
    /// `region`.
    pub region: String,
}

/// The display options of a field definition (`getDisplayOptions('view')`)
/// and whether its display is configurable, for base fields that are not
/// in the stored display.
#[derive(Debug, Clone)]
pub struct FieldDisplayDefault {
    /// The field name.
    pub name: String,
    /// `isDisplayConfigurable('view')`.
    pub configurable: bool,
    /// The display options (`type`, `label`, `weight`, `settings`, ...);
    /// empty when the definition has none.
    pub options: PhpArray,
}

/// An extra field (`hook_entity_extra_field_info()`, display part).
#[derive(Debug, Clone)]
pub struct ExtraField {
    /// The name (`links`).
    pub name: String,
    /// The default weight.
    pub weight: i64,
    /// `visible` (default TRUE).
    pub visible: bool,
}

/// The display used to render entities of one bundle in one view mode.
#[derive(Debug, Clone)]
pub struct RenderDisplay {
    /// The config ID (`node.article.default`), or the ID of the runtime
    /// display when none is stored (`node.article.full`).
    pub id: String,
    /// Whether the display comes from config.
    pub stored: bool,
    /// The view mode of the display (`default`).
    pub mode: String,
    /// The requested view mode (`originalMode`, `full`).
    pub original_mode: String,
    /// The visible components in `getComponents()` order.
    pub components: Vec<DisplayComponent>,
}

impl RenderDisplay {
    /// `getComponent($name)`.
    pub fn component(&self, name: &str) -> Option<&DisplayComponent> {
        self.components.iter().find(|c| c.name == name)
    }
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn is_enabled(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// A component from display options (`EntityDisplayBase::setComponent()`
/// with the formatter plugin manager's `prepareConfiguration()`): default
/// formatter settings are merged in; unknown formatters keep their stored
/// settings.
fn component(name: &str, options: &PhpArray, default_region: &str) -> DisplayComponent {
    let formatter = options
        .get("type")
        .and_then(rupal_typed_data::php::to_string);
    let stored = match options.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let settings = formatter
        .as_deref()
        .and_then(|f| settings(f, &stored).ok())
        .unwrap_or(stored);
    DisplayComponent {
        name: name.to_owned(),
        formatter,
        label: options
            .get("label")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| "above".to_owned()),
        settings,
        third_party_settings: match options.get("third_party_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        },
        weight: options.get("weight").cloned().unwrap_or(Value::Int(0)),
        region: options
            .get("region")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| default_region.to_owned()),
    }
}

/// `EntityViewDisplay::collectRenderDisplays()` for one bundle, with
/// `EntityDisplayBase::init()`.
///
/// `config` returns a stored config object by name. `fields` are the field
/// definitions of the bundle in definition order (base fields first);
/// `extra_fields` the display extra fields of the bundle.
pub fn collect_render_display<'a>(
    config: impl Fn(&str) -> Option<&'a PhpArray>,
    entity_type: &str,
    bundle: &str,
    view_mode: &str,
    fields: &[FieldDisplayDefault],
    extra_fields: &[ExtraField],
) -> RenderDisplay {
    let mut candidates = Vec::new();
    if view_mode != "default" {
        candidates.push(format!("{entity_type}.{bundle}.{view_mode}"));
    }
    candidates.push(format!("{entity_type}.{bundle}.default"));
    let found = candidates.iter().find_map(|id| {
        config(&format!("core.entity_view_display.{id}"))
            .filter(|d| is_enabled(d.get("status")))
            .map(|d| (id.clone(), d))
    });
    let (id, stored, mode, data) = match found {
        Some((id, d)) => {
            let mode = text(d.get("mode"));
            (id, true, mode, d.clone())
        }
        None => (
            format!("{entity_type}.{bundle}.{view_mode}"),
            false,
            view_mode.to_owned(),
            PhpArray::new(),
        ),
    };
    let content = match data.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    let hidden = match data.get("hidden") {
        Some(Value::Array(h)) => h.clone(),
        _ => PhpArray::new(),
    };
    let mut components: Vec<DisplayComponent> = content
        .iter()
        .filter_map(|(k, v)| {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            match v {
                Value::Array(o) => Some(component(&name, o, "content")),
                _ => None,
            }
        })
        .collect();
    // init(): only for official view modes (not `_custom`).
    if mode != "_custom" {
        for extra in extra_fields {
            let known = components.iter().any(|c| c.name == extra.name)
                || hidden.contains_key(extra.name.as_str());
            if !known && extra.visible {
                let mut o = PhpArray::new();
                o.insert("weight", Value::Int(extra.weight));
                components.push(component(&extra.name, &o, "content"));
            }
        }
        for f in fields {
            let in_content = components.iter().any(|c| c.name == f.name);
            let in_hidden = hidden.contains_key(f.name.as_str());
            if f.configurable && (in_content || in_hidden) {
                continue;
            }
            let region = text(f.options.get("region"));
            if region == "hidden" {
                components.retain(|c| c.name != f.name);
            } else if !f.options.is_empty() {
                let mut region_default = PhpArray::new();
                region_default.insert("region", Value::str("content"));
                let options = array_union(&f.options, &region_default);
                let c = component(&f.name, &options, "content");
                match components.iter_mut().find(|x| x.name == f.name) {
                    Some(x) => *x = c,
                    None => components.push(c),
                }
            }
        }
    }
    components.retain(|c| c.region != "hidden");
    RenderDisplay {
        id,
        stored,
        mode,
        original_mode: view_mode.to_owned(),
        components,
    }
}

/// The field facts of `FormatterBase::view()`.
#[derive(Debug, Clone)]
pub struct FieldViewInfo<'a> {
    /// `getLabel()`.
    pub label: &'a str,
    /// The field type.
    pub field_type: &'a str,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// `getFieldStorageDefinition()->isMultiple()`.
    pub multiple: bool,
    /// The host entity type.
    pub entity_type: &'a str,
    /// The host bundle.
    pub bundle: &'a str,
    /// The host entity (`#object`).
    pub object: &'a Value,
    /// `$items->getLangcode()`.
    pub langcode: &'a str,
    /// The view mode (`originalMode`).
    pub view_mode: &'a str,
}

/// `FormatterBase::view()`: the formatter's elements, wrapped in
/// `#theme => field` when there are children.
///
/// # Errors
///
/// An unknown formatter.
pub fn field_view(
    component: &DisplayComponent,
    info: &FieldViewInfo<'_>,
    ctx: FormatterContext<'_>,
    items: &[PhpArray],
) -> Result<PhpArray, FormatterError> {
    let formatter = component
        .formatter
        .as_deref()
        .ok_or_else(|| FormatterError::Unknown(String::new()))?;
    let elements = view_elements(formatter, &component.settings, ctx, items)?;
    if elements.is_empty() {
        return Ok(elements);
    }
    Ok(field_wrapper(component, info, elements))
}

/// The `#theme => field` wrapper of `FormatterBase::view()` around the
/// elements of a formatter (for formatters that a module builds itself,
/// like `comment_default`).
#[must_use]
pub fn field_wrapper(
    component: &DisplayComponent,
    info: &FieldViewInfo<'_>,
    elements: PhpArray,
) -> PhpArray {
    let formatter = component.formatter.as_deref().unwrap_or_default();
    let mut out = PhpArray::new();
    out.insert("#theme", Value::str("field"));
    out.insert("#title", Value::str(info.label));
    out.insert("#label_display", Value::str(&component.label));
    out.insert("#view_mode", Value::str(info.view_mode));
    out.insert("#language", Value::str(info.langcode));
    out.insert("#field_name", Value::str(&component.name));
    out.insert("#field_type", Value::str(info.field_type));
    out.insert("#field_translatable", Value::Bool(info.translatable));
    out.insert("#entity_type", Value::str(info.entity_type));
    out.insert("#bundle", Value::str(info.bundle));
    out.insert("#object", info.object.clone());
    out.insert("#formatter", Value::str(formatter));
    out.insert("#is_multiple", Value::Bool(info.multiple));
    out.insert(
        "#third_party_settings",
        Value::Array(component.third_party_settings.clone()),
    );
    for (k, v) in elements.iter() {
        out.insert(k.clone(), v.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, Value)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, v.clone());
        }
        a
    }

    #[test]
    fn runtime_display_adds_base_field_defaults() {
        let mut content = PhpArray::new();
        content.insert(
            "body",
            Value::Array(options(&[
                ("type", Value::str("text_default")),
                ("label", Value::str("hidden")),
                ("weight", Value::Int(0)),
                ("region", Value::str("content")),
            ])),
        );
        content.insert(
            "links",
            Value::Array(options(&[
                ("weight", Value::Int(100)),
                ("region", Value::str("content")),
            ])),
        );
        let display = options(&[
            ("status", Value::Bool(true)),
            ("mode", Value::str("default")),
            ("content", Value::Array(content)),
        ]);
        let fields = [
            FieldDisplayDefault {
                name: "title".into(),
                configurable: true,
                options: options(&[
                    ("label", Value::str("hidden")),
                    ("type", Value::str("string")),
                    ("weight", Value::Int(-5)),
                ]),
            },
            FieldDisplayDefault {
                name: "body".into(),
                configurable: true,
                options: PhpArray::new(),
            },
        ];
        let d = collect_render_display(
            |name| (name == "core.entity_view_display.node.article.default").then_some(&display),
            "node",
            "article",
            "full",
            &fields,
            &[],
        );
        assert_eq!(d.id, "node.article.default");
        assert_eq!(d.original_mode, "full");
        let names: Vec<&str> = d.components.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["body", "links", "title"]);
        let title = d.component("title").unwrap();
        assert_eq!(title.region, "content");
        assert_eq!(
            title.settings.get("link_to_entity"),
            Some(&Value::Bool(false))
        );
    }
}
