//! Rupal port of the Drupal core module `block_content` (`docs/guides/modules/block_content.md`).
//!
//! - [`form`][]: the content block add, edit and delete forms, the add page.
//! - [`block`][]: the `block_content:<uuid>` block plugin and the entity view.
//! - [`types`][], [`type_form`][]: the block type list, add and edit forms.
//! - `BlockContentHooks::help()`.
//!
//! The `block_content` entity type and its tables are in rupal-entity; the
//! content block list (`/admin/content/block`) is the `block_content` view.

rupal_hook::module!("block_content");

pub mod block;
pub mod form;
pub mod revisions;
pub mod type_delete;
pub mod type_form;
pub mod types;

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "block_content";

/// `BlockContentHooks::help()` (`t()` with PHP's source strings).
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    if args.route_name != "help.page.block_content" {
        return Ok(None);
    }
    let u = |path: &str| Value::str(&args.url(path));
    let field = u("/admin/help/field");
    let field_ui = if args.module_exists("field_ui") {
        u("/admin/help/field_ui")
    } else {
        Value::str("#")
    };
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    // On Rupal's themes the documentation sentence is left out (the
    // wording table).
    o.push_str(&format!("<p>{}</p>", t(
        "The Block Content module manages the creation, editing, and deletion of content blocks. Content blocks are field-able content entities managed by the <a href=\":field\">Field module</a>. For more information, see the <a href=\":block-content\">online documentation for the Block Content module</a>.",
        &[
            (":block-content", Value::str("https://www.drupal.org/documentation/modules/block_content")),
            (":field", field.clone()),
        ],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Creating and managing block types", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "Users with the <em>Administer block types</em> permission can create and edit block types with fields and display settings, from the <a href=\":types\">Block types</a> page under the Structure menu. For more information about managing fields and display settings, see the <a href=\":field-ui\">Field UI module help</a> and <a href=\":field\">Field module help</a>.",
        &[
            (":types", u("/admin/structure/block-content")),
            (":field-ui", field_ui),
            (":field", field),
        ],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Creating content blocks", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "Users with the <em>Administer block content</em> or <em>Create new content block</em> permissions for an individual block type are able to add content blocks. These can be created on the <a href=\":add-content-block\">Add content block page</a> or on the <em>Place block</em> modal on the <a href=\":block-layout\">Block Layout page</a> and are reusable across the entire site. Content blocks created in Layout Builder for a content type or individual node layouts are not reusable and also called inline blocks.",
        &[
            (":add-content-block", u("/block/add")),
            (":block-layout", u("/admin/structure/block")),
        ],
    )));
    o.push_str("</dl>");
    Ok(Some(o))
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "block_content",
    include_str!("../default_config/block_content.yml")
);

// Update registrations of the module.
mod updates;
