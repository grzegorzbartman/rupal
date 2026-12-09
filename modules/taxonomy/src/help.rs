//! The text of `help.page.taxonomy` (`TaxonomyHooks::help()`; the hook is `crate::help`): PHP's source strings
//! through `t()`; a page in a Rupal theme leaves out the paragraph that
//! only links the drupal.org documentation.

use rupal_page::help::{HelpEnv, el, help_url, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// The text of `help.page.taxonomy`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let field_ui = help_url_if(env, "field_ui");
    let admin = url_value(env, "/admin/structure/taxonomy");
    let entity_reference = help_url(env, "entity_reference");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Taxonomy module allows users who have permission to create and edit content to categorize (tag) content of that type. Users who have the <em>Administer vocabularies and terms</em> <a href=\":permissions\" title=\"Taxonomy module permissions\">permission</a> can add <em>vocabularies</em> that contain a set of related <em>terms</em>. The terms in a vocabulary can either be pre-set by an administrator or built gradually as content is added and edited. Terms may be organized hierarchically if desired.", &[(":permissions", url_value(env, "/admin/people/permissions/module/taxonomy"))])));
    if !env.rupal_theme() {
        o.push_str(&el("p", &t("For more information, see the <a href=\":taxonomy\">online documentation for the Taxonomy module</a>.", &[(":taxonomy", Value::str("https://www.drupal.org/docs/8/core/modules/taxonomy"))])));
    }
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Managing vocabularies", &[])));
    o.push_str(&el("dd", &t("Users who have the <em>Administer vocabularies and terms</em> permission can add and edit vocabularies from the <a href=\":taxonomy_admin\">Taxonomy administration page</a>. Vocabularies can be deleted from their <em>Edit vocabulary</em> page. Users with the <em>Taxonomy term: Administer fields</em> permission may add additional fields for terms in that vocabulary using the <a href=\":field_ui\">Field UI module</a>.", &[(":taxonomy_admin", admin.clone()), (":field_ui", field_ui.clone())])));
    o.push_str(&el("dt", &t("Managing terms", &[])));
    o.push_str("<dd>");
    o.push_str(&t("Users who have the <em>Administer vocabularies and terms</em> permission or the <em>Edit terms</em> permission for a particular vocabulary can add, edit, and organize the terms in a vocabulary from a vocabulary's term listing page, which can be accessed by going to the <a href=\":taxonomy_admin\">Taxonomy administration page</a> and clicking <em>List terms</em> in the <em>Operations</em> column. Users must have the <em>Administer vocabularies and terms</em> permission or the <em>Delete terms</em> permission for a particular vocabulary to delete terms.", &[(":taxonomy_admin", admin)]));
    o.push_str(" </dd>");
    o.push_str(&el("dt", &t("Classifying entity content", &[])));
    o.push_str(&el("dd", &t("A user with the <em>Administer fields</em> permission for a certain entity type may add <em>Taxonomy term</em> reference fields to the entity type, which will allow entities to be classified using taxonomy terms. See the <a href=\":entity_reference\">Entity Reference help</a> for more information about reference fields. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them.", &[(":field_ui", field_ui), (":field", help_url(env, "field")), (":entity_reference", entity_reference.clone())])));
    o.push_str(&el(
        "dt",
        &t("Adding new terms during content creation", &[]),
    ));
    o.push_str(&el("dd", &t("Allowing users to add new terms gradually builds a vocabulary as content is added and edited. Users can add new terms if either of the two <em>Autocomplete</em> widgets is chosen for the Taxonomy term reference field in the <em>Manage form display</em> page for the field. You will also need to enable the <em>Create referenced entities if they don't already exist</em> option, and restrict the field to one vocabulary.", &[])));
    o.push_str(&el("dt", &t("Configuring displays and form displays", &[])));
    // PHP closes this `<dd>` with `</li></ul></dd>`.
    o.push_str("<dd>");
    o.push_str(&t("See the <a href=\":entity_reference\">Entity Reference help</a> page for the field widgets and formatters that can be configured for any reference field on the <em>Manage display</em> and <em>Manage form display</em> pages. Taxonomy additionally provides an <em>RSS category</em> formatter that displays nothing when the entity item is displayed as HTML, but displays an RSS category instead of a list when the entity item is displayed in an RSS feed.", &[(":entity_reference", entity_reference)]));
    o.push_str("</li></ul></dd>");
    o.push_str("</dl>");
    o
}
