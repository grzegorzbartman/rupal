//! The layouts of `layout_builder.layouts.yml`: `layout_twocol_section`,
//! `layout_threecol_section` (`MultiWidthLayoutBase`: the `column_widths`
//! setting and the `layout--<template>--<widths>` class) and
//! `layout_fourcol_section` (`LayoutDefault`).

use std::borrow::Cow;

use rupal_module_layout_discovery::{
    Layout, LayoutConfiguration, LayoutDefault, LayoutDefinition, LayoutPlugin,
    configuration_with_defaults, default_build,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

const FIRST_SECOND: &[(&str, &str)] = &[("first", "First"), ("second", "Second")];
const THREE: &[(&str, &str)] = &[("first", "First"), ("second", "Second"), ("third", "Third")];
const FOUR: &[(&str, &str)] = &[
    ("first", "First"),
    ("second", "Second"),
    ("third", "Third"),
    ("fourth", "Fourth"),
];

/// `layout_twocol_section`.
pub const TWOCOL_SECTION: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Two column"),
    category: Cow::Borrowed("Columns: 2"),
    provider: "layout_builder",
    path: Cow::Borrowed("layouts/twocol_section"),
    template: Cow::Borrowed("layout--twocol-section"),
    library: Some("layout_builder/twocol_section"),
    default_region: "first",
    regions: FIRST_SECOND,
    default_width: Some("50-50"),
};

/// `layout_threecol_section`.
pub const THREECOL_SECTION: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Three column"),
    category: Cow::Borrowed("Columns: 3"),
    provider: "layout_builder",
    path: Cow::Borrowed("layouts/threecol_section"),
    template: Cow::Borrowed("layout--threecol-section"),
    library: Some("layout_builder/threecol_section"),
    default_region: "second",
    regions: THREE,
    default_width: Some("25-50-25"),
};

/// `layout_fourcol_section`.
pub const FOURCOL_SECTION: LayoutDefinition = LayoutDefinition {
    label: Cow::Borrowed("Four column"),
    category: Cow::Borrowed("Columns: 4"),
    provider: "layout_builder",
    path: Cow::Borrowed("layouts/fourcol_section"),
    template: Cow::Borrowed("layout--fourcol-section"),
    library: Some("layout_builder/fourcol_section"),
    default_region: "first",
    regions: FOUR,
    default_width: None,
};

/// `MultiWidthLayoutBase`.
#[derive(Debug)]
pub struct MultiWidthLayout {
    configuration: PhpArray,
}

impl LayoutPlugin for MultiWidthLayout {
    fn configuration(&self) -> &PhpArray {
        &self.configuration
    }

    fn build(&self, id: &str, definition: &LayoutDefinition, regions: &PhpArray) -> PhpArray {
        let mut build = default_build(id, definition, &self.configuration, regions);
        let widths = match self.configuration.get("column_widths") {
            Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => String::new(),
        };
        let mut classes = PhpArray::new();
        classes.push(Value::str("layout"));
        classes.push(Value::str(&definition.template));
        classes.push(Value::str(&format!("{}--{widths}", definition.template)));
        let mut attributes = match build.get("#attributes") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        attributes.insert("class", Value::Array(classes));
        build.insert("#attributes", Value::Array(attributes));
        build
    }
}

/// `TwoColumnLayout` (`layout_twocol_section`).
#[plugin(Layout, id = "layout_twocol_section", definition = TWOCOL_SECTION)]
#[derive(Debug)]
pub struct TwoColumnLayout(pub MultiWidthLayout);

/// `ThreeColumnLayout` (`layout_threecol_section`).
#[plugin(Layout, id = "layout_threecol_section", definition = THREECOL_SECTION)]
#[derive(Debug)]
pub struct ThreeColumnLayout(pub MultiWidthLayout);

/// `layout_fourcol_section` (`LayoutDefault`).
#[plugin(Layout, id = "layout_fourcol_section", definition = FOURCOL_SECTION)]
#[derive(Debug)]
pub struct FourColumnLayout(pub LayoutDefault);

impl CreatePlugin<Layout> for TwoColumnLayout {
    fn create(args: CreateArgs<'_, Layout>) -> Result<Self, PluginError> {
        Ok(Self(MultiWidthLayout {
            configuration: configuration_with_defaults(args.definition, &args.configuration.0),
        }))
    }
}

impl CreatePlugin<Layout> for ThreeColumnLayout {
    fn create(args: CreateArgs<'_, Layout>) -> Result<Self, PluginError> {
        Ok(Self(MultiWidthLayout {
            configuration: configuration_with_defaults(args.definition, &args.configuration.0),
        }))
    }
}

impl CreatePlugin<Layout> for FourColumnLayout {
    fn create(args: CreateArgs<'_, Layout>) -> Result<Self, PluginError> {
        let LayoutConfiguration(settings) = args.configuration;
        Ok(Self(LayoutDefault::new(args.definition, &settings)))
    }
}

macro_rules! delegate {
    ($t:ty) => {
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

delegate!(TwoColumnLayout);
delegate!(ThreeColumnLayout);
delegate!(FourColumnLayout);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_width_classes() {
        let mut settings = PhpArray::new();
        settings.insert("label", Value::str("Top"));
        settings.insert("column_widths", Value::str("67-33"));
        let layout = MultiWidthLayout {
            configuration: configuration_with_defaults(&TWOCOL_SECTION, &settings),
        };
        let build = layout.build("layout_twocol_section", &TWOCOL_SECTION, &PhpArray::new());
        let Some(Value::Array(attrs)) = build.get("#attributes") else {
            panic!("no attributes");
        };
        let Some(Value::Array(classes)) = attrs.get("class") else {
            panic!("no class");
        };
        let classes: Vec<_> = classes.iter().filter_map(|(_, v)| v.as_str()).collect();
        assert_eq!(
            classes,
            [
                "layout",
                "layout--twocol-section",
                "layout--twocol-section--67-33"
            ]
        );
    }
}
