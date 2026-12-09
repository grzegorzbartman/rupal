//! `BlockHooks::help()`. The texts go through `t()`
//! with PHP's source strings.

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `BlockHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.block" => Some(page(args)),
        "block.admin_display" | "block.admin_display_theme" => Some(admin_display(args)),
        _ => None,
    })
}

fn admin_display(args: &HelpArgs<'_>) -> String {
    let page = args.ctx;
    let theme = match args.raw("theme") {
        "" => page
            .config
            .string("system.theme", &["default"])
            .unwrap_or_default(),
        t => t.to_owned(),
    };
    let name = rupal_extension::find(&theme)
        .and_then(|t| t.info_str("name"))
        .map_or_else(|| theme.clone(), str::to_owned);
    format!(
        "<p>{}</p><p><a href=\"{}\">{}</a></p>",
        t(
            "Block placement is specific to each theme on your site. Changes will not be saved until you click <em>Save blocks</em> at the bottom of the page.",
            &[],
        ),
        args.url(&format!("/admin/structure/block/demo/{theme}")),
        t(
            "Demonstrate block regions (@theme)",
            &[("@theme", Value::str(&name))],
        )
    )
}

fn page(args: &HelpArgs<'_>) -> String {
    let block_content = if args.module_exists("block_content") {
        Value::str(&args.url("/admin/help/block_content"))
    } else {
        Value::str("#")
    };
    let blocks = Value::str(&args.url("/admin/structure/block"));
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    // On Rupal's themes the documentation sentence is left out (the
    // wording table).
    o.push_str(&format!("<p>{}</p>", t(
        "The Block module allows you to place blocks in regions of your installed themes, and configure block settings. For more information, see the <a href=\":blocks-documentation\">online documentation for the Block module</a>.",
        &[(":blocks-documentation", Value::str("https://www.drupal.org/documentation/modules/block/"))],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!("<dt>{}</dt>", t("Placing and moving blocks", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "You can place a new block in a region by selecting <em>Place block</em> on the <a href=\":blocks\">Block layout page</a>. Once a block is placed, it can be moved to a different region by drag-and-drop or by using the <em>Region</em> drop-down list, and then clicking <em>Save blocks</em>.",
        &[(":blocks", blocks.clone())],
    )));
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Toggling between different themes", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "Blocks are placed and configured specifically for each theme. The Block layout page opens with the default theme, but you can toggle to other installed themes.",
        &[],
    )));
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Demonstrating block regions for a theme", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "You can see where the regions are for the current theme by clicking the <em>Demonstrate block regions</em> link on the <a href=\":blocks\">Block layout page</a>. Regions are specific to each theme.",
        &[(":blocks", blocks.clone())],
    )));
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Configuring block settings", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "To change the settings of an individual block click on the <em>Configure</em> link on the <a href=\":blocks\">Block layout page</a>. The available options vary depending on the module that provides the block. For all blocks you can change the block title and toggle whether to display it.",
        &[(":blocks", blocks)],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Controlling visibility", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "You can control the visibility of a block by restricting it to specific pages, content types, and/or roles by setting the appropriate options under <em>Visibility settings</em> of the block configuration.",
        &[],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Adding content blocks", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "You can add content blocks, if the <em>Block Content</em> module is installed. For more information, see the <a href=\":blockcontent-help\">Block Content help page</a>.",
        &[(":blockcontent-help", block_content)],
    )));
    o.push_str("</dl>");
    o
}
