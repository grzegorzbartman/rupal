//! `MediaHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t, url_value};
use rupal_php_compat::Value;

/// `MediaHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.media" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.media`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Media module manages the creation, editing, deletion, settings, and display of media. Items are typically images, documents, slideshows, YouTube videos, tweets, Instagram photos, etc. You can reference media items from any other content on your site. For more information, see the <a href=\":media\">online documentation for the Media module</a>.", &[(":media", Value::str("https://www.drupal.org/docs/8/core/modules/media"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Creating media items", &[])));
    o.push_str(&el("dd", &t("When a new media item is created, the Media module records basic information about it, including the author, date of creation, and the <a href=\":media-type\">media type</a>. It also manages the <em>publishing options</em>, which define whether or not the item is published. Default settings can be configured for each type of media on your site.", &[(":media-type", url_value(env, "/admin/structure/media"))])));
    o.push_str(&el("dt", &t("Listing media items", &[])));
    o.push_str(&el("dd", &t("Media items are listed at the <a href=\":media-collection\">media administration page</a>.", &[(":media-collection", url_value(env, "/admin/content/media"))])));
    o.push_str(&el("dt", &t("Creating custom media types", &[])));
    o.push_str(&el("dd", &t("The Media module gives users with the <em>Administer media types</em> permission the ability to <a href=\":media-new\">create new media types</a> in addition to the default ones already configured. Each media type has an associated media source (such as the image source) which support thumbnail generation and metadata extraction. Fields managed by the <a href=\":field\">Field module</a> may be added for storing that metadata, such as width and height, as well as any other associated values.", &[(":media-new", url_value(env, "/admin/structure/media/add")), (":field", help_url(env, "field"))])));
    o.push_str(&el("dt", &t("Creating revisions", &[])));
    o.push_str(&el("dd", &t("The Media module also enables you to create multiple versions of any media item, and revert to older versions using the <em>Revision information</em> settings.", &[])));
    o.push_str(&el("dt", &t("User permissions", &[])));
    o.push_str(&el("dd", &t("The Media module makes a number of permissions available, which can be set by role on the <a href=\":permissions\">permissions page</a>.", &[(":permissions", url_value(env, "/admin/people/permissions/module/media"))])));
    o.push_str(&el("dt", &t("Adding media to other content", &[])));
    o.push_str(&el("dd", &t("Users with permission to administer content types can add media support by adding a media reference field to the content type on the content type administration page. (The same is true of block types, taxonomy terms, user profiles, and other content that supports fields.) A media reference field can refer to any configured media type. It is possible to allow multiple media types in the same field.", &[])));
    o.push_str("</dl>");
    o.push_str(&el(
        "h2",
        &t(
            "Differences between Media, File, and Image reference fields",
            &[],
        ),
    ));
    o.push_str(&el("p", &t("<em>Media</em> reference fields offer several advantages over basic <em>File</em> and <em>Image</em> references:", &[])));
    o.push_str("<ul>");
    o.push_str(&el(
        "li",
        &t(
            "Media reference fields can reference multiple media types in the same field.",
            &[],
        ),
    ));
    o.push_str(&el("li", &t("Fields can also be added to media types themselves, which means that custom metadata like descriptions and taxonomy tags can be added for the referenced media. (Basic file and image fields do not support this.)", &[])));
    o.push_str(&el("li", &t("Media types for audio and video files are provided by default, so there is no need for additional configuration to upload these media.", &[])));
    o.push_str(&el("li", &t("Contributed or custom projects can provide additional media sources (such as third-party websites, Twitter, etc.).", &[])));
    o.push_str(&el("li", &t("Existing media items can be reused on any other content items with a media reference field.", &[])));
    o.push_str("</ul>");
    o.push_str(&el("p", &t("Use <em>Media</em> reference fields for most files, images, audio, videos, and remote media. Use <em>File</em> or <em>Image</em> reference fields when creating your own media types, or for legacy files and images created before installing the Media module.", &[])));
    o
}
