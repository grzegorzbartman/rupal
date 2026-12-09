//! `ViewsHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url_if, t};
use rupal_php_compat::Value;

/// `ViewsHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.views" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.views`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Views module provides a back end to fetch information from content, user accounts, taxonomy terms, and other entities from the database and present it to the user as a grid, HTML list, table, unformatted list, etc. The resulting displays are known generally as <em>views</em>.", &[])));
    // The drupal.org documentation, on the legacy path only.
    if !env.rupal_theme() {
        o.push_str(&el("p", &t("For more information, see the <a href=\":views\">online documentation for the Views module</a>.", &[(":views", Value::str("https://www.drupal.org/documentation/modules/views"))])));
    }
    o.push_str(&el("p", &t("In order to create and modify your own views using the administration and configuration user interface, you will need to install either the Views UI module in core or a contributed module that provides a user interface for Views. See the <a href=\":views-ui\">Views UI module help page</a> for more information.", &[(":views-ui", help_url_if(env, "views_ui"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el(
        "dt",
        &t("Adding functionality to administrative pages", &[]),
    ));
    o.push_str(&el("dd", &t("The Views module adds functionality to some core administration pages. For example, <em>admin/content</em> uses Views to filter and sort content. With Views uninstalled, <em>admin/content</em> is more limited.", &[])));
    // Contrib projects on drupal.org, on the legacy path only.
    if !env.rupal_theme() {
        o.push_str(&el("dt", &t("Expanding Views functionality", &[])));
        o.push_str(&el("dd", &t("Contributed projects that support the Views module can be found in the <a href=\":node\">online documentation for Views-related contributed modules</a>.", &[(":node", Value::str("https://www.drupal.org/documentation/modules/views/add-ons"))])));
    }
    o.push_str(&el("dt", &t("Improving table accessibility", &[])));
    o.push_str(&el("dd", &t("Views tables include semantic markup to improve accessibility. Data cells are automatically associated with header cells through id and header attributes. To improve the accessibility of your tables you can add descriptive elements within the Views table settings. The <em>caption</em> element can introduce context for a table, making it easier to understand. The <em>summary</em> element can provide an overview of how the data has been organized and how to navigate the table. Both the caption and summary are visible by default and also implemented according to HTML5 guidelines.", &[])));
    o.push_str(&el("dt", &t("Working with multilingual views", &[])));
    o.push_str(&el("dd", &t("If your site has multiple languages and translated entities, each result row in a view will contain one translation of each involved entity (a view can involve multiple entities if it uses relationships). You can use a filter to restrict your view to one language: without filtering, if an entity has three translations it will add three rows to the results; if you filter by language, at most one result will appear (it could be zero if that particular entity does not have a translation matching your language filter choice). If a view uses relationships, each entity in the relationship needs to be filtered separately. You can filter a view to a fixed language choice, such as English or Spanish, or to the language selected by the page the view is displayed on (the language that is selected for the page by the language detection settings either for Content or User interface).", &[])));
    o.push_str(&el("dd", &t("Because each result row contains a specific translation of each entity, field-level filters are also relative to these entity translations. For example, if your view has a filter that specifies that the entity title should contain a particular English word, you will presumably filter out all rows containing Chinese translations, since they will not contain the English word. If your view also has a second filter specifying that the title should contain a particular Chinese word, and if you are using \"And\" logic for filtering, you will presumably end up with no results in the view, because there are probably not any entity translations containing both the English and Chinese words in the title.", &[])));
    o.push_str(&el("dd", &t("Independent of filtering, you can choose the display language (the language used to display the entities and their fields) via a setting on the display. Your language choices are the same as the filter language choices, with an additional choice of \"Content language of view row\" and \"Original language of content in view row\", which means to display each entity in the result row using the language that entity has or in which it was originally created. In theory, this would give you the flexibility to filter to French translations, for instance, and then display the results in Spanish. The more usual choices would be to use the same language choices for the display language and each entity filter in the view, or to use the Row language setting for the display.", &[])));
    o.push_str("</dl>");
    o
}
