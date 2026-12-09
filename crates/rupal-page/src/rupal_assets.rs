//! The assets of a page in a Rupal theme:
//! Rupal's own libraries (`rupal_template::libraries`), the page's attached
//! Drupal library names resolved through Rupal's library map, one aggregate
//! per kind when `system.performance` asks for it. No Drupal library, no
//! `drupalSettings`, no file of the docroot.

use rupal_php_compat::PhpArray;
use rupal_render::Element;

use crate::context::PageContext;

/// Whether `system.performance` `<kind>.preprocess` is on (`css`, `js`).
fn preprocess(ctx: &PageContext, kind: &str) -> bool {
    ctx.config
        .value("system.performance", &[kind, "preprocess"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v))
}

/// The `styles`, `scripts` and `scripts_bottom` variables of a page in the
/// Rupal theme `theme` with the attached library names `libraries`.
pub(crate) fn page_variables(
    ctx: &PageContext,
    theme: &str,
    libraries: &[String],
    placeholders: &PhpArray,
    variables: &mut Vec<(&'static str, Element)>,
) {
    let (css, js) = rupal_template::libraries::page_tags(
        theme,
        libraries,
        preprocess(ctx, "css"),
        preprocess(ctx, "js"),
    );
    if placeholders.contains_key("styles") {
        variables.push(("styles", Element::markup(css)));
    }
    if placeholders.contains_key("scripts") || placeholders.contains_key("scripts_bottom") {
        variables.push(("scripts", Element::markup(js)));
        variables.push(("scripts_bottom", Element::new()));
    }
}
