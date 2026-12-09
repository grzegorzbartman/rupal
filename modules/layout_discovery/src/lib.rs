//! Rupal port of the Drupal core module `layout_discovery` (`docs/guides/modules/layout_builder.md`).
//!
//! - [`Layout`][]: the layout plugin type (`plugin.manager.core.layout`), with
//!   [`LayoutDefinition`] (the keys of `*.layouts.yml`) and [`LayoutPlugin`]
//!   (`LayoutInterface::build()`).
//! - The core layouts of `layout_discovery.layouts.yml`: `layout_onecol`,
//!   `layout_twocol`, `layout_twocol_bricks`, `layout_threecol_25_50_25`,
//!   `layout_threecol_33_34_33` ([`LayoutDefault`]).
//! - [`preprocess_layout()`][]: `LayoutDiscoveryThemeHooks::preprocessLayout()`.
//! - [`hook_theme`][]: the `layout` theme hook and one hook per layout
//!   (`LayoutPluginManager::getThemeImplementations()`, as recorded from PHP).
//!
//! The layout templates stay Twig files of the PHP docroot
//! (`core/modules/layout_discovery/layouts/*/layout--*.html.twig`), found
//! through the theme registry.

rupal_hook::module!("layout_discovery");

pub mod hook_theme;

use std::borrow::Cow;

use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "layout_discovery";

/// The PHP class of a layout definition (`#layout`).
pub const LAYOUT_DEFINITION_CLASS: &str = "Drupal\\Core\\Layout\\LayoutDefinition";

/// The name of the `layout` initial preprocess callback.
pub const PREPROCESS_LAYOUT: &str =
    "Drupal\\layout_discovery\\Hook\\LayoutDiscoveryThemeHooks:preprocessLayout";

/// A layout definition (`LayoutDefinition`, one entry of `*.layouts.yml`).
#[derive(Debug, Clone)]
pub struct LayoutDefinition {
    /// `label`.
    pub label: Cow<'static, str>,
    /// `category`.
    pub category: Cow<'static, str>,
    /// The extension that provides the layout.
    pub provider: &'static str,
    /// `path` of `*.layouts.yml`, relative to the provider
    /// ([`Self::template_path`] is the full one).
    pub path: Cow<'static, str>,
    /// `template` (`layout--onecol`).
    pub template: Cow<'static, str>,
    /// `library` (`layout_discovery/onecol`), if any.
    pub library: Option<&'static str>,
    /// `default_region`.
    pub default_region: &'static str,
    /// `regions`: machine name and label, in definition order.
    pub regions: &'static [(&'static str, &'static str)],
    /// The default `column_widths` of `MultiWidthLayoutBase` layouts
    /// (layout_builder's section layouts); `None` for `LayoutDefault`.
    pub default_width: Option<&'static str>,
}

impl LayoutDefinition {
    /// `getPath()`: the provider's declared path and `path`, as
    /// `LayoutPluginManager::processDefinition()` sets it.
    pub fn template_path(&self) -> String {
        extension_folder(self.provider, &self.path)
    }

    /// `getThemeHook()`: the template name with `_` for `-`.
    pub fn theme_hook(&self) -> String {
        self.template.replace('-', "_")
    }

    /// `getRegionNames()`.
    pub fn region_names(&self) -> impl Iterator<Item = &'static str> {
        self.regions.iter().map(|(name, _)| *name)
    }

    /// The `#layout` value (a `LayoutDefinition` object with the keys that
    /// templates and preprocess callbacks read).
    pub fn to_php(&self, id: &str) -> Value {
        let mut props = PhpArray::new();
        props.insert("id", Value::str(id));
        props.insert("label", Value::str(&self.label));
        props.insert("category", Value::str(&self.category));
        props.insert("path", Value::str(&self.template_path()));
        props.insert("template", Value::str(&self.template));
        props.insert("theme_hook", Value::str(&self.theme_hook()));
        props.insert("default_region", Value::str(self.default_region));
        let mut regions = PhpArray::new();
        for (name, label) in self.regions {
            let mut r = PhpArray::new();
            r.insert("label", Value::str(label));
            regions.insert(*name, Value::Array(r));
        }
        props.insert("regions", Value::Array(regions));
        Value::Object(PhpObject {
            class: ClassName::new(LAYOUT_DEFINITION_CLASS),
            props,
        })
    }
}

/// The configuration of a layout plugin (`layout_settings` of a section).
#[derive(Debug, Clone, Default)]
pub struct LayoutConfiguration(pub PhpArray);

/// `LayoutInterface`.
pub trait LayoutPlugin: Send + Sync + std::fmt::Debug {
    /// `getConfiguration()`: the settings with the defaults.
    fn configuration(&self) -> &PhpArray;

    /// `build($regions)`: the layout render array. `regions` are the region
    /// contents by name (unknown regions are dropped, the definition order
    /// is kept).
    fn build(&self, id: &str, definition: &LayoutDefinition, regions: &PhpArray) -> PhpArray;
}

rupal_plugin::declare_plugin_type! {
    /// `plugin.manager.core.layout`
    pub struct Layout: "core.layout" {
        definition = LayoutDefinition;
        instance = dyn LayoutPlugin;
        configuration = LayoutConfiguration;
    }
}

/// `LayoutDefault::defaultConfiguration()` (+ `MultiWidthLayoutBase`'s
/// `column_widths`) merged under the given settings
/// (`setConfiguration()`: `NestedArray::mergeDeep(defaults, $configuration)`).
pub fn configuration_with_defaults(definition: &LayoutDefinition, settings: &PhpArray) -> PhpArray {
    let mut c = PhpArray::new();
    c.insert("label", Value::str(""));
    if let Some(w) = definition.default_width {
        c.insert("column_widths", Value::str(w));
    }
    for (k, v) in settings.iter() {
        c.insert(k.clone(), v.clone());
    }
    c
}

/// `LayoutDefault::build()`.
pub fn default_build(
    id: &str,
    definition: &LayoutDefinition,
    configuration: &PhpArray,
    regions: &PhpArray,
) -> PhpArray {
    let mut build = PhpArray::new();
    for name in definition.region_names() {
        if let Some(v) = regions.get(name) {
            build.insert(name, v.clone());
        }
    }
    build.insert("#in_preview", Value::Bool(false));
    build.insert("#settings", Value::Array(configuration.clone()));
    build.insert("#layout", definition.to_php(id));
    build.insert("#theme", Value::str(&definition.theme_hook()));
    if let Some(library) = definition.library {
        let mut libraries = PhpArray::new();
        libraries.push(Value::str(library));
        let mut attached = PhpArray::new();
        attached.insert("library", Value::Array(libraries));
        build.insert("#attached", Value::Array(attached));
    }
    build
}

/// `LayoutDefault`: the class of the layouts that name none.
#[derive(Debug)]
pub struct LayoutDefault {
    configuration: PhpArray,
}

impl LayoutDefault {
    /// A layout with its settings (defaults merged in).
    pub fn new(definition: &LayoutDefinition, settings: &PhpArray) -> Self {
        Self {
            configuration: configuration_with_defaults(definition, settings),
        }
    }
}

impl LayoutPlugin for LayoutDefault {
    fn configuration(&self) -> &PhpArray {
        &self.configuration
    }

    fn build(&self, id: &str, definition: &LayoutDefinition, regions: &PhpArray) -> PhpArray {
        default_build(id, definition, &self.configuration, regions)
    }
}

macro_rules! default_layout {
    ($t:ident, $id:literal, $def:expr) => {
        #[doc = concat!("The `", $id, "` layout (`LayoutDefault`).")]
        #[plugin(Layout, id = $id, definition = $def)]
        #[derive(Debug)]
        pub struct $t(pub LayoutDefault);

        impl CreatePlugin<Layout> for $t {
            fn create(args: CreateArgs<'_, Layout>) -> Result<Self, PluginError> {
                Ok(Self(LayoutDefault::new(
                    args.definition,
                    &args.configuration.0,
                )))
            }
        }

        impl LayoutPlugin for $t {
            fn configuration(&self) -> &PhpArray {
                self.0.configuration()
            }

            fn build(
                &self,
                id: &str,
                definition: &LayoutDefinition,
                regions: &PhpArray,
            ) -> PhpArray {
                self.0.build(id, definition, regions)
            }
        }
    };
}

/// A folder of the extension `provider`: its declared path and `folder`.
#[must_use]
pub fn extension_folder(provider: &str, folder: &str) -> String {
    let base = rupal_extension::path(provider).unwrap_or_default();
    format!("{base}/{folder}")
}

/// The `layout_onecol` layout definition.
pub const ONECOL: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("One column"),
    category: Cow::Borrowed("Columns: 1"),
    provider: "layout_discovery",
    path: Cow::Borrowed("layouts/onecol"),
    template: Cow::Borrowed("layout--onecol"),
    library: Some("layout_discovery/onecol"),
    default_region: "content",
    regions: &[("content", "Content")],
    default_width: None,
};

default_layout!(OneColLayout, "layout_onecol", ONECOL);

/// The `layout_twocol` layout definition.
pub const TWOCOL: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Two column"),
    category: Cow::Borrowed("Columns: 2"),
    provider: "layout_discovery",
    path: Cow::Borrowed("layouts/twocol"),
    template: Cow::Borrowed("layout--twocol"),
    library: Some("layout_discovery/twocol"),
    default_region: "first",
    regions: &[
        ("top", "Top"),
        ("first", "First"),
        ("second", "Second"),
        ("bottom", "Bottom"),
    ],
    default_width: None,
};

default_layout!(TwoColLayout, "layout_twocol", TWOCOL);

/// The `layout_twocol_bricks` layout definition.
pub const TWOCOL_BRICKS: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Two column bricks"),
    category: Cow::Borrowed("Columns: 2"),
    provider: "layout_discovery",
    path: Cow::Borrowed("layouts/twocol_bricks"),
    template: Cow::Borrowed("layout--twocol-bricks"),
    library: Some("layout_discovery/twocol_bricks"),
    default_region: "middle",
    regions: &[
        ("top", "Top"),
        ("first_above", "First above"),
        ("second_above", "Second above"),
        ("middle", "Middle"),
        ("first_below", "First below"),
        ("second_below", "Second below"),
        ("bottom", "Bottom"),
    ],
    default_width: None,
};

default_layout!(TwoColBricksLayout, "layout_twocol_bricks", TWOCOL_BRICKS);

/// The `layout_threecol_25_50_25` layout definition.
pub const THREECOL_25_50_25: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Three column 25/50/25"),
    category: Cow::Borrowed("Columns: 3"),
    provider: "layout_discovery",
    path: Cow::Borrowed("layouts/threecol_25_50_25"),
    template: Cow::Borrowed("layout--threecol-25-50-25"),
    library: Some("layout_discovery/threecol_25_50_25"),
    default_region: "second",
    regions: &[
        ("top", "Top"),
        ("first", "First"),
        ("second", "Second"),
        ("third", "Third"),
        ("bottom", "Bottom"),
    ],
    default_width: None,
};

default_layout!(
    ThreeCol255025Layout,
    "layout_threecol_25_50_25",
    THREECOL_25_50_25
);

/// The `layout_threecol_33_34_33` layout definition.
pub const THREECOL_33_34_33: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Three column 33/34/33"),
    category: Cow::Borrowed("Columns: 3"),
    provider: "layout_discovery",
    path: Cow::Borrowed("layouts/threecol_33_34_33"),
    template: Cow::Borrowed("layout--threecol-33-34-33"),
    library: Some("layout_discovery/threecol_33_34_33"),
    default_region: "first",
    regions: &[
        ("top", "Top"),
        ("first", "First"),
        ("second", "Second"),
        ("third", "Third"),
        ("bottom", "Bottom"),
    ],
    default_width: None,
};

default_layout!(
    ThreeCol333433Layout,
    "layout_threecol_33_34_33",
    THREECOL_33_34_33
);

fn is_child(k: &ArrayKey) -> bool {
    !matches!(k, ArrayKey::Str(s) if s.first() == Some(&b'#'))
}

/// `LayoutDiscoveryThemeHooks::preprocessLayout()`: `settings`, `layout`,
/// `in_preview` from the element, an `Attribute` per region in
/// `region_attributes`.
pub fn preprocess_layout(v: &mut PhpArray) {
    let content = match v.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    let get = |k: &str, default: Value| content.get(k).cloned().unwrap_or(default);
    v.insert("settings", get("#settings", Value::Array(PhpArray::new())));
    v.insert("layout", get("#layout", Value::Array(PhpArray::new())));
    v.insert("in_preview", get("#in_preview", Value::Bool(false)));
    let mut content = content;
    let mut region_attributes = match v.get("region_attributes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let names: Vec<ArrayKey> = content
        .iter()
        .filter(|(k, val)| is_child(k) && !matches!(val, Value::Null))
        .map(|(k, _)| k.clone())
        .collect();
    for name in names {
        let Some(Value::Array(region)) = content.get_mut(name.clone()) else {
            continue;
        };
        let attributes = match region.get("#attributes") {
            Some(Value::Array(a)) => a.clone(),
            _ => {
                region.insert("#attributes", Value::Array(PhpArray::new()));
                PhpArray::new()
            }
        };
        region_attributes.insert(name, rupal_theme::values::attribute_value(attributes));
    }
    v.insert("content", Value::Array(content));
    v.insert("region_attributes", Value::Array(region_attributes));
}

/// Registers `preprocessLayout()`.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    args.preprocess
        .register(PREPROCESS_LAYOUT, |v, _| preprocess_layout(v));
}

// Update registrations of the module.
pub mod help;
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_keeps_definition_region_order() {
        let def = TWOCOL;
        let mut regions = PhpArray::new();
        regions.insert("second", Value::Array(PhpArray::new()));
        regions.insert("first", Value::Array(PhpArray::new()));
        regions.insert("unknown", Value::Array(PhpArray::new()));
        let layout = LayoutDefault::new(&def, &PhpArray::new());
        let build = layout.build("layout_twocol", &def, &regions);
        let keys: Vec<_> = build
            .iter()
            .filter(|(k, _)| is_child(k))
            .map(|(k, _)| k.clone())
            .collect();
        assert_eq!(keys, [ArrayKey::str("first"), ArrayKey::str("second")]);
        assert_eq!(build.get("#theme"), Some(&Value::str("layout__twocol")));
    }

    #[test]
    fn preprocess_adds_region_attributes() {
        let mut region = PhpArray::new();
        region.insert("x", Value::Array(PhpArray::new()));
        let mut content = PhpArray::new();
        content.insert("content", Value::Array(region));
        content.insert("#settings", Value::Array(PhpArray::new()));
        let mut v = PhpArray::new();
        v.insert("content", Value::Array(content));
        preprocess_layout(&mut v);
        let Some(Value::Array(ra)) = v.get("region_attributes") else {
            panic!("no region_attributes");
        };
        assert!(
            ra.get("content")
                .is_some_and(rupal_theme::values::is_attribute)
        );
    }
}
