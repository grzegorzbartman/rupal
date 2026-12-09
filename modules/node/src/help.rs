//! `NodeHelpHooks::help()`. The node access rebuild
//! reminder is not ported (Rupal sites have no pending node access rebuild:
//! `node_access_needs_rebuild` is never set). The texts go through `t()`
//! with PHP's source strings.

use rupal_page::PageError;
use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `$type->label()` of the route's node type.
fn type_label(args: &HelpArgs<'_>) -> Value {
    let id = args.raw("node_type");
    Value::str(
        &args
            .ctx
            .config
            .string(&format!("node.type.{id}"), &["name"])
            .unwrap_or_else(|| id.to_owned()),
    )
}

/// `$type->getHelp()` through `Xss::filterAdmin()` (`''` when empty).
fn type_help(args: &HelpArgs<'_>, bundle: &str) -> String {
    let help = args
        .ctx
        .config
        .get(&format!("node.type.{bundle}"))
        .and_then(|t| t.get("help").cloned())
        .unwrap_or(Value::Null);
    if rupal_render::markup::php_empty(&help) {
        return String::new();
    }
    rupal_component::xss::filter_admin(
        help.as_str().unwrap_or_default(),
        &rupal_routing::default_filter_protocols(),
    )
}

/// `NodeHelpHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    let p = |t: String| Some(format!("<p>{t}</p>"));
    Ok(match args.route_name {
        "help.page.node" => Some(page(args)),
        "node.type_add" => p(t(
            "Individual content types can have different fields, behaviors, and permissions assigned to them.",
            &[],
        )),
        "entity.entity_form_display.node.default" | "entity.entity_form_display.node.form_mode" => {
            p(t(
                "Content items can be edited using different form modes. Here, you can define which fields are shown and hidden when %type content is edited in each form mode, and define how the field form widgets are displayed in each form mode.",
                &[("%type", type_label(args))],
            ))
        }
        "entity.entity_view_display_overview.node" => p(t(
            "This page lists all available view modes for %type. Click <em>Manage</em> on any enabled view mode to configure which fields are shown and how they are displayed.",
            &[("%type", type_label(args))],
        )),
        // `getViewModes('node')[$view_mode_name]['label']`; the `default`
        // view mode has no view mode entity: its label is its name.
        "entity.entity_view_display.node.default" | "entity.entity_view_display.node.view_mode" => {
            let mode = match args.raw("view_mode_name") {
                "" => "default",
                m => m,
            };
            let label = args
                .ctx
                .config
                .string(&format!("core.entity_view_mode.node.{mode}"), &["label"])
                .unwrap_or_else(|| mode.to_owned());
            p(t(
                "Configure which fields are shown and how they are displayed when %type content is displayed in <em>@view_mode</em> view mode. Use the drag handles to reorder fields, and drag fields to the <em>Disabled</em> region to hide them.",
                &[
                    ("%type", type_label(args)),
                    ("@view_mode", Value::str(&label)),
                ],
            ))
        }
        "entity.node.version_history" => p(t(
            "Revisions allow you to track differences between multiple versions of your content, and revert to older versions.",
            &[],
        )),
        "node.add" => Some(type_help(args, args.raw("node_type"))),
        "entity.node.edit_form" => {
            // The node's bundle needs the loaded node; with no node type
            // help text the answer is '' for every node.
            let any_help = args
                .ctx
                .config
                .objects
                .iter()
                .filter(|(n, _)| n.starts_with("node.type."))
                .any(|(_, t)| !t.get("help").is_none_or(rupal_render::markup::php_empty));
            if any_help {
                return Err(PageError::NotImplemented(
                    "hook_help() entity.node.edit_form: the node type's help".into(),
                ));
            }
            None
        }
        _ => None,
    })
}

fn page(args: &HelpArgs<'_>) -> String {
    let u = |path: &str| Value::str(&args.url(path));
    let field = u("/admin/help/field");
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    // On Rupal's themes the documentation sentence is left out (the
    // wording table).
    o.push_str(&format!("<p>{}</p>", t(
        "The Node module manages the creation, editing, deletion, settings, and display of the main site content. Content items managed by the Node module are typically displayed as pages on your site, and include a title, some meta-data (author, creation time, content type, etc.), and optional fields containing text or other data (fields are managed by the <a href=\":field\">Field module</a>). For more information, see the <a href=\":node\">online documentation for the Node module</a>.",
        &[
            (":node", Value::str("https://www.drupal.org/docs/core-modules-and-themes/core-modules/node-module")),
            (":field", field.clone()),
        ],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!("<dt>{}</dt>", t("Creating content", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "When new content is created, the Node module records basic information about the content, including the author, date of creation, and the <a href=\":content-type\">Content type</a>. It also manages the <em>publishing options</em>, which define whether or not the content is published, promoted, and/or sticky at the top of content lists. Default settings can be configured for each <a href=\":content-type\">type of content</a> on your site.",
        &[(":content-type", u("/admin/structure/types"))],
    )));
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Creating custom content types", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "The Node module gives users with the <em>Administer content types</em> permission the ability to <a href=\":content-new\">create new content types</a> in addition to the default ones already configured. Creating custom content types gives you the flexibility to add <a href=\":field\">fields</a> and configure default settings that suit the differing needs of various site content.",
        &[
            (":content-new", u("/admin/structure/types/add")),
            (":field", field),
        ],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Administering content", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "The <a href=\":content\">Content</a> page lists your content, allowing you add new content, filter, edit or delete existing content, or perform bulk operations on existing content.",
        &[(":content", u("/admin/content"))],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Creating revisions", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "The Node module also enables you to create multiple versions of any content, and revert to older versions using the <em>Revision information</em> settings.",
        &[],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("User permissions", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "The Node module makes a number of permissions available for each content type, which can be set by role on the <a href=\":permissions\">permissions page</a>.",
        &[(":permissions", u("/admin/people/permissions/module/node"))],
    )));
    o.push_str("</dl>");
    o
}
