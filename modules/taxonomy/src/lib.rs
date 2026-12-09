//! Rupal port of the Drupal core module `taxonomy` (`docs/guides/modules/taxonomy.md`): the admin UI of vocabularies and
//! terms.
//!
//! - [`vocabulary`]: `VocabularyListBuilder` (`entity.taxonomy_vocabulary.collection`,
//!   a table for one vocabulary, the draggable form
//!   `taxonomy_overview_vocabularies` for more), `VocabularyForm`,
//!   `VocabularyDeleteForm`, `VocabularyResetForm`.
//! - [`overview`]: `OverviewTerms` (`taxonomy_overview_terms`): the term
//!   tree with drag weights and parents, its submit and "Reset to alphabetical".
//! - [`term`]: `TermForm` (add and edit, form display widgets plus the
//!   `relations` details) and `TermDeleteForm`.
//! - [`log`]: the `taxonomy` channel rows of the term and vocabulary forms.
//! - [`tree`]: `TermStorage::loadTree()`, `getVocabularyHierarchyType()`.
//!
//! The entity type (`taxonomy_term`) and its storage are in rupal-entity; the
//! term page is the `taxonomy_term` view (modules/views).

rupal_hook::module!("taxonomy");

pub mod help;
pub mod log;
pub mod overview;
pub mod revisions;
pub mod term;
pub mod tree;
pub mod vocabulary;

use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "taxonomy";

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    rupal_form::php::list(items)
}

pub(crate) fn setup(e: impl std::fmt::Display) -> rupal_page::PageError {
    rupal_page::PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

pub(crate) fn route_url(
    route: &str,
    params: &[(&str, Value)],
    options: PhpArray,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, v.clone());
    }
    rupal_routing::Url::from_route(route, p, options)
}

pub(crate) fn url_value(route: &str, params: &[(&str, Value)], options: PhpArray) -> Value {
    rupal_theme::values::url_value(&route_url(route, params, options))
}

/// `data-dialog-options` of a modal delete link (`{"width":880}`).
pub(crate) fn dialog_attributes(classes: &[&str]) -> PhpArray {
    arr(&[
        ("class", list(classes)),
        ("data-dialog-type", Value::str("modal")),
        ("data-dialog-options", Value::str("{\"width\":880}")),
    ])
}

/// `Cache::invalidateTags()`: bumps the `cachetags` rows (never deletes them).
pub(crate) async fn invalidate(conn: &rupal_database::Connection, tags: &[String]) {
    let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
    let _ = rupal_field::crud::invalidate(conn, &tags).await;
}

/// The site default language (`system.site:default_langcode`).
pub(crate) fn default_langcode(ctx: &rupal_page::PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

/// `TaxonomyHooks::help()` (`help.page.taxonomy`
/// revision 5, `help::page()`).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    Ok(match args.route_name {
        "help.page.taxonomy" => Some(help::page(&*args)),
        "entity.taxonomy_vocabulary.collection" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "Taxonomy is for categorizing content. Terms are grouped into vocabularies. For example, a vocabulary called \"Fruit\" would contain the terms \"Apple\" and \"Banana\".",
                &[],
            )
        )),
        _ => None,
    })
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("taxonomy", include_str!("../default_config/taxonomy.yml"));

// Update registrations of the module.
mod updates;
