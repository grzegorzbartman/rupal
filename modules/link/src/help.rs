//! `LinkHooks::help()`. On Rupal's themes
//! the documentation sentence is left out (the wording table of
//! `rupal_string_translation::wording`).

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `LinkHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.link" => Some(page(&|p| args.url(p), args.module_exists("field_ui"))),
        _ => None,
    })
}

/// The text of `help.page.link`; `url` makes the URL of an internal path,
/// `field_ui` is `moduleExists('field_ui')`.
#[must_use]
pub fn page(url: &dyn Fn(&str) -> String, field_ui: bool) -> String {
    let field_ui = Value::str(&if field_ui {
        url("/admin/help/field_ui")
    } else {
        "#".to_owned()
    });
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{}</p>", t(
        "The Link module allows you to create fields that contain internal or external URLs and optional link text. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":link\">online documentation for the Link module</a>.",
        &[
            (":field", Value::str(&url("/admin/help/field"))),
            (":field_ui", field_ui.clone()),
            (":link", Value::str("https://www.drupal.org/documentation/modules/link")),
        ],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    let mut item = |dt: String, dd: String| o.push_str(&format!("<dt>{dt}</dt><dd>{dd}</dd>"));
    item(
        t("Managing and displaying link fields", &[]),
        t(
            "The <em>settings</em> and the <em>display</em> of the link field can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.",
            &[(":field_ui", field_ui)],
        ),
    );
    item(
        t("Setting the allowed link type", &[]),
        t(
            "In the field settings you can define the allowed link type to be <em>internal links only</em>, <em>external links only</em>, or <em>both internal and external links</em>. <em>Internal links only</em> and <em>both internal and external links</em> options enable an autocomplete widget for internal links, so a user does not have to copy or remember a URL.",
            &[],
        ),
    );
    item(
        t("Adding link text", &[]),
        t(
            "In the field settings you can define additional link text to be <em>optional</em> or <em>required</em> in any link field.",
            &[],
        ),
    );
    item(
        t("Displaying link text", &[]),
        t(
            "If link text has been submitted for a URL, then by default this link text is displayed as a link to the URL. If you want to display both the link text <em>and</em> the URL, choose the appropriate link format from the drop-down menu in the <em>Manage display</em> page. If you only want to display the URL even if link text has been submitted, choose <em>Link</em> as the format, and then change its <em>Format settings</em> to display <em>URL only</em>.",
            &[],
        ),
    );
    item(
        t("Adding attributes to links", &[]),
        t(
            "You can add attributes to links, by changing the <em>Format settings</em> in the <em>Manage display</em> page. Adding <em>rel=\"nofollow\"</em> notifies search engines that links should not be followed.",
            &[],
        ),
    );
    item(
        t("Validating URLs", &[]),
        t(
            "All links are validated after a link field is filled in. They can include anchors or query strings.",
            &[],
        ),
    );
    o.push_str("</dl>");
    o
}
