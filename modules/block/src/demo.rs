//! `BlockController::demo()` (route `block.admin_demo`,
//! `/admin/structure/block/demo/{theme}`, `_access_theme` and `administer
//! blocks`): the block region demonstration. The page is a `#type page` render array in the demonstrated theme
//! (rupal-http's `AdminDemoNegotiator`): each visible region shows its
//! label, and the top of the page links back to the block layout.
//!
//! A Rupal theme's regions are its `ThemeDefinition::regions`; a Drupal
//! theme's are the declared `regions` minus `regions_hidden` (and
//! `page_top`, `page_bottom`), as `ActiveTheme::listVisibleRegions()`.

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr};
use rupal_page::controller::ControllerResponse;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// `ThemeExtensionList` defaults of a theme without `regions`.
const DEFAULT_REGIONS: &[(&str, &str)] = &[
    ("sidebar_first", "Left sidebar"),
    ("sidebar_second", "Right sidebar"),
    ("content", "Content"),
    ("header", "Header"),
    ("primary_menu", "Primary menu"),
    ("secondary_menu", "Secondary menu"),
    ("footer", "Footer"),
    ("highlighted", "Highlighted"),
    ("help", "Help"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
    ("breadcrumb", "Breadcrumb"),
];

/// `listVisibleRegions()` of `theme`: (machine name, label) in order, and
/// the theme's name (`ThemeHandler::getName()`). `None`: no such theme.
#[must_use]
pub fn visible_regions(theme: &str) -> Option<(String, Vec<(String, String)>)> {
    if let Some(def) = rupal_template::theme(theme) {
        let regions = def
            .regions
            .iter()
            .filter(|(name, _)| !matches!(*name, "page_top" | "page_bottom"))
            .map(|(n, l)| ((*n).to_owned(), (*l).to_owned()))
            .collect();
        return Some((def.label.to_owned(), regions));
    }
    let ext =
        rupal_extension::find(theme).filter(|e| e.kind == rupal_extension::ExtensionKind::Theme)?;
    let mut hidden: Vec<String> = vec!["page_top".into(), "page_bottom".into()];
    if let Some(list) = ext.info_get("regions_hidden") {
        hidden.extend(list.strings().into_iter().map(str::to_owned));
    }
    let regions: Vec<(String, String)> = match ext.info_get("regions").map(|r| r.pairs()) {
        Some(map) if !map.is_empty() => map
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.as_str().unwrap_or(k).to_owned()))
            .collect(),
        _ => DEFAULT_REGIONS
            .iter()
            .map(|(n, l)| ((*n).to_owned(), (*l).to_owned()))
            .collect(),
    };
    Some((
        ext.label().to_owned(),
        regions
            .into_iter()
            .filter(|(n, _)| !hidden.contains(n))
            .collect(),
    ))
}

/// The `#type page` render array of the demonstration of `theme`.
#[must_use]
pub fn demo_page(
    name: &str,
    regions: &[(String, String)],
    theme: &str,
    default_theme: &str,
) -> PhpArray {
    let mut page = arr(&[
        ("#title", Value::str(&rupal_component::html::escape(name))),
        ("#type", Value::str("page")),
    ]);
    let mut settings = PhpArray::new();
    settings.insert(
        "path",
        Value::Array(arr(&[("currentPathIsAdmin", Value::Bool(true))])),
    );
    let mut attached = arr(&[
        ("drupalSettings", Value::Array(settings)),
        ("library", admin_list::list(&["block/drupal.block.admin"])),
    ]);
    for (region, label) in regions {
        page.insert(
            region.as_str(),
            Value::Array(arr(&[(
                "block_description",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!(
                        "<div class=\"block-region demo-block\">{}</div>",
                        rupal_component::html::escape(label)
                    )),
                )])),
            )])),
        );
    }
    let url = if theme == default_theme {
        rupal_routing::Url::from_route("block.admin_display", PhpArray::new(), PhpArray::new())
    } else {
        rupal_routing::Url::from_route(
            "block.admin_display_theme",
            arr(&[("theme", Value::str(theme))]),
            PhpArray::new(),
        )
    };
    let backlink = arr(&[
        ("#type", Value::str("link")),
        ("#title", t("Exit block region demonstration", &[])),
        ("#url", rupal_theme::values::url_value(&url)),
        (
            "#options",
            Value::Array(arr(&[(
                "attributes",
                Value::Array(arr(&[(
                    "class",
                    admin_list::list(&["block-demo-backlink"]),
                )])),
            )])),
        ),
        ("#weight", Value::Int(-10)),
    ]);
    if rupal_template::is_rupal_theme(theme) {
        // A Rupal theme prints no `page_top`: the link leads the content
        // region (or the first region).
        let region = regions
            .iter()
            .find(|(r, _)| r == "content")
            .or_else(|| regions.first())
            .map(|(r, _)| r.clone());
        if let Some(region) = region
            && let Some(Value::Array(r)) = page.get_mut(region.as_str())
        {
            let mut first = arr(&[("backlink", Value::Array(backlink))]);
            for (k, v) in r.iter() {
                first.insert(k.clone(), v.clone());
            }
            *r = first;
        }
    } else {
        attached.insert(
            "page_top",
            Value::Array(arr(&[("backlink", Value::Array(backlink))])),
        );
    }
    page.insert("#attached", Value::Array(attached));
    page
}

fn demo(ctx: &PageContext) -> Result<ControllerResponse, PageError> {
    let theme = ctx.request.raw_parameter("theme").unwrap_or_default();
    // ThemeHandler::hasUi(): installed and not hidden (the access check
    // allows only such themes).
    if !ctx.installed_themes.iter().any(|t| t == theme) {
        return Err(PageError::NotFound);
    }
    let (name, regions) = visible_regions(theme).ok_or(PageError::NotFound)?;
    let default_theme = ctx
        .config
        .value("system.theme", &["default"])
        .map(rupal_page::context::php_text)
        .unwrap_or_default();
    // `$themeIsDefault`: the default theme against the active theme (the
    // demonstrated one).
    admin_list::page(&demo_page(&name, &regions, theme, &default_theme))
}

rupal_page::request_controller!(
    /// `BlockController::demo()`.
    BlockDemoController,
    "Drupal\\block\\Controller\\BlockController.demo",
    |ctx, _request| { demo(ctx) }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rupal_theme_regions() {
        let (name, regions) = visible_regions("rupal_front").expect("theme");
        assert_eq!(name, "Rupal Front");
        assert!(regions.iter().any(|(n, _)| n == "content"));
        assert!(!regions.iter().any(|(n, _)| n == "page_top"));
        let page = demo_page(&name, &regions, "rupal_front", "rupal_front");
        assert_eq!(page.get("#type").and_then(Value::as_str), Some("page"));
        let content = page
            .get("content")
            .and_then(|c| c.get("block_description"))
            .and_then(|d| d.get("#markup"))
            .map(rupal_page::context::php_text)
            .unwrap_or_default();
        assert!(content.starts_with("<div class=\"block-region demo-block\">"));
        // The link back leads the content region of a Rupal theme.
        let first = page
            .get("content")
            .and_then(Value::as_array)
            .and_then(|c| c.iter().next().map(|(k, _)| rupal_form::php::key_str(k)));
        assert_eq!(first.as_deref(), Some("backlink"));
    }
}
