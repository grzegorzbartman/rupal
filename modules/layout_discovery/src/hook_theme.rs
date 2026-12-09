// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the layout_discovery module: the `layout`
//! theme hook and one hook per layout plugin
//! (`LayoutPluginManager::getThemeImplementations()`, recorded from PHP with
//! layout_builder and navigation enabled).

use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

use crate::extension_folder as folder;

rupal_theme::register_extension_theme!(module "layout_discovery", layout_discovery);

/// `hook_theme()` of the layout_discovery module.
pub fn layout_discovery_hooks() -> Vec<ThemeHookDef> {
    let layout = |hook: &str, template: &str, path: &str| {
        ThemeHookDef::new(hook)
            .render_element("content")
            .base_hook("layout")
            .template(template)
            .path(path)
    };
    vec![
        ThemeHookDef::new("layout")
            .render_element("content")
            .initial_preprocess(crate::PREPROCESS_LAYOUT),
        layout(
            "layout__twocol_section",
            "layout--twocol-section",
            &folder("layout_builder", "layouts/twocol_section"),
        ),
        layout(
            "layout__threecol_section",
            "layout--threecol-section",
            &folder("layout_builder", "layouts/threecol_section"),
        ),
        layout(
            "layout__fourcol_section",
            "layout--fourcol-section",
            &folder("layout_builder", "layouts/fourcol_section"),
        ),
        layout(
            "layout__onecol",
            "layout--onecol",
            &folder("layout_discovery", "layouts/onecol"),
        ),
        layout(
            "layout__twocol",
            "layout--twocol",
            &folder("layout_discovery", "layouts/twocol"),
        ),
        layout(
            "layout__twocol_bricks",
            "layout--twocol-bricks",
            &folder("layout_discovery", "layouts/twocol_bricks"),
        ),
        layout(
            "layout__threecol_25_50_25",
            "layout--threecol-25-50-25",
            &folder("layout_discovery", "layouts/threecol_25_50_25"),
        ),
        layout(
            "layout__threecol_33_34_33",
            "layout--threecol-33-34-33",
            &folder("layout_discovery", "layouts/threecol_33_34_33"),
        ),
        layout("navigation", "navigation", &folder("navigation", "layouts")),
    ]
}

/// The layout_discovery module.
pub fn layout_discovery() -> ExtensionTheme {
    ExtensionTheme {
        hooks: layout_discovery_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}
