//! `MediaLibraryHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t, url_value};
use rupal_php_compat::Value;

/// `MediaLibraryHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.media_library" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.media_library`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Media Library module provides a rich, visual interface for managing media, and allows media to be reused in entity reference fields or embedded into text content. It overrides the <a href=\":media-collection\">media administration page</a>, allowing users to toggle between the existing table-style interface and a new grid-style interface for browsing and performing administrative operations on media.", &[(":media-collection", url_value(env, "/admin/content/media"))])));
    o.push_str(&el("p", &t("To learn more about media management, begin by reviewing the <a href=\":media-help\">documentation for the Media module</a>. For more information about the media library and related functionality, see the <a href=\":media-library-handbook\">online documentation for the Media Library module</a>.", &[(":media-help", help_url(env, "media")), (":media-library-handbook", Value::str("https://www.drupal.org/docs/8/core/modules/media-library-module"))])));
    o.push_str(&el("h2", &t("Selection dialog", &[])));
    o.push_str(&el("p", &t("When selecting media for an entity reference field or a text editor, Media Library opens a modal dialog to help users easily find and select media. The modal dialog can toggle between a grid-style and table-style interface, and new media items can be uploaded directly into it.", &[])));
    o.push_str(&el("p", &t("Within the dialog, media items are divided up by type. If more than one media type can be selected by the user, the available types will be displayed as a set of vertical tabs. To users who have appropriate permissions, each media type may also present a short form allowing you to upload or create new media items of that type.", &[])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Grid-style vs. table-style interface", &[])));
    o.push_str(&el("dd", &t("The Media Library module provides a new grid-style interface for the media administration page that displays media as thumbnails, with minimal textual information, allowing users to visually browse media in their site. The existing table-style interface is better suited to displaying additional information about media items, in addition to being more accessible to users with assistive technology.", &[])));
    o.push_str(&el(
        "dt",
        &t("Reusing media in entity reference fields", &[]),
    ));
    o.push_str(&el("dd", &t("Any entity reference field that references media can use the media library. To enable, configure the form display for the field to use the \"Media library\" widget.", &[])));
    o.push_str(&el("dt", &t("Embedding media in text content", &[])));
    o.push_str(&el("dd", &t("To use the media library within CKEditor, you must add the \"Insert from Media Library\" button to the CKEditor toolbar, and enable the \"Embed media\" filter in the text format associated with the text editor.", &[])));
    o.push_str("</dl>");
    o.push_str(&el("h2", &t("Customize", &[])));
    o.push_str("<ul>");
    o.push_str("<li>");
    if env.module_exists("views_ui") && env.has_permission("administer views") {
        // PHP passes `:views_ui`: the link keeps its `:views-ui` placeholder.
        o.push_str(&t(
            "Both the table-style and grid-style interfaces are regular views and can be customized via the <a href=\":views-ui\">Views UI</a>, including sorting and filtering. This is the case for both the administration page and the modal dialog.",
            &[(":views_ui", url_value(env, "/admin/structure/views"))],
        ));
    } else {
        o.push_str(&t(
            "Both the table-style and grid-style interfaces are regular views and can be customized via the Views UI, including sorting and filtering. This is the case for both the administration page and the modal dialog.",
            &[],
        ));
    }
    o.push_str("</li>");
    o.push_str(&el("li", &t("In the grid-style interface, the fields that are displayed (including which image style is used for images) can be customized by configuring the \"Media library\" view mode for each of your <a href=\":media-types\">media types</a>. The thumbnail images in the grid-style interface can be customized by configuring the \"Media Library thumbnail (220×220)\" image style.", &[(":media-types", url_value(env, "/admin/structure/media"))])));
    o.push_str(&el("li", &t("When adding new media items within the modal dialog, the fields that are displayed can be customized by configuring the \"Media library\" form mode for each of your <a href=\":media-types\">media types</a>.", &[(":media-types", url_value(env, "/admin/structure/media"))])));
    o.push_str("</ul>");
    o
}
