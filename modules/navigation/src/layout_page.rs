//! "Navigation blocks" (`layout_builder.navigation.view`,
//! `/admin/config/user-interface/navigation-block`): the
//! blocks of the navigation sidebar (`navigation.block_layout`, section 0)
//! by region in their order, read-only. PHP's `LayoutForm` is the Layout
//! Builder UI (edit mode, drag and drop, block forms in the off-canvas
//! dialog); it is not ported: a POST answers 501. `NavigationHooks::help()`
//! for its routes and the module help page.

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::sidebar::{conf, section_components};

async fn layout_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    if request.method == "POST" {
        return Err(PageError::NotImplemented(
            "editing the navigation layout (the Layout Builder UI of LayoutForm)".into(),
        ));
    }
    let mut build = PhpArray::new();
    build.insert(
        "intro",
        Value::Array(arr(&[(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                rupal_form::php::to_str(&t(
                    "The blocks of the navigation sidebar, in their order. Changing them is not available in Rupal yet.",
                    &[]
                ))
            )),
        )])),
    );
    for (region, components) in section_components(ctx)? {
        let mut header = PhpArray::new();
        header.push(t("Block", &[]));
        header.push(t("Plugin", &[]));
        let mut rows = PhpArray::new();
        for c in &components {
            let mut row = PhpArray::new();
            row.push(Value::str(&conf(&c.configuration, "label")));
            row.push(Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!(
                        "<code>{}</code>",
                        rupal_component::html::escape(&conf(&c.configuration, "id"))
                    )),
                )])),
            )])));
            rows.push(Value::Array(row));
        }
        let title = if region == "footer" {
            "Footer"
        } else {
            "Content"
        };
        let mut table = admin_list::table(ctx, header, rows, t("No blocks in this region.", &[]));
        table.insert("#caption", t(title, &[]));
        build.insert(region.as_str(), Value::Array(table));
    }
    build.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:navigation.block_layout"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    let mut response = admin_list::page(&build)?;
    if let ControllerResponse::Page(page) = &mut response {
        // LayoutBuilderController::title().
        page.title = Some(t(
            "Edit layout for %label",
            &[("%label", Value::str("Navigation"))],
        ));
    }
    Ok(response)
}

rupal_page::request_controller!(
    /// `LayoutForm` of the navigation section storage (read-only).
    NavigationLayoutController,
    "Drupal\\navigation\\Form\\LayoutForm",
    |ctx, request| { layout_page(ctx, request).await }
);

/// `NavigationHooks::help()`: the module help page and the navigation
/// layout routes (the routes of other section storages go to
/// layout_builder's help in PHP, which is not ported).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    use rupal_page::help::t;
    let p = |s: String| format!("<p>{s}</p>");
    Ok(match args.route_name {
        "help.page.navigation" => Some(format!(
            "<h3>{}</h3>{}{}",
            t("About", &[]),
            p(t(
                "The Navigation module provides a left-aligned, collapsible, vertical sidebar navigation.",
                &[]
            )),
            // The drupal.org documentation link: legacy path only.
            if args.rupal_theme() {
                String::new()
            } else {
                p(t(
                    "For more information, see the <a href=\":docs\">online documentation for the Navigation module</a>.",
                    &[(
                        ":docs",
                        Value::str(
                            "https://www.drupal.org/docs/develop/core-modules-and-themes/core-modules/navigation-module",
                        ),
                    )],
                ))
            }
        )),
        r if r.starts_with("layout_builder.navigation.") => Some(format!(
            "{}{}",
            p(t(
                "This layout builder tool allows you to configure the blocks in the navigation toolbar.",
                &[]
            )),
            p(t(
                "Forms and links inside the content of the layout builder tool are disabled in Edit mode.",
                &[]
            ))
        )),
        _ => None,
    })
}
