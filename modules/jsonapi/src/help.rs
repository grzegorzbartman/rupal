//! `JsonapiHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpOutput, el, t};
use rupal_php_compat::Value;

/// `JsonapiHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.jsonapi" => Some(page()),
        _ => None,
    })
}

/// The text of `help.page.jsonapi`.
#[must_use]
pub fn page() -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The JSON:API module is a fully compliant implementation of the <a href=\":spec\">JSON:API Specification</a>. By following shared conventions, you can increase productivity, take advantage of generalized tooling, and focus on what matters: your application. Clients built around JSON:API are able to take advantage of features like efficient response caching, which can sometimes eliminate network requests entirely. For more information, see the <a href=\":docs\">online documentation for the JSON:API module</a>.", &[(":spec", Value::str("https://jsonapi.org")), (":docs", Value::str("https://www.drupal.org/docs/8/modules/json-api"))])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("General", &[])));
    o.push_str(&el("dd", &t("JSON:API is a particular implementation of REST that provides conventions for resource relationships, collections, filters, pagination, and sorting. These conventions help developers build clients faster and encourages reuse of code.", &[])));
    o.push_str(&el("dd", &t("The <a href=\":jsonapi-docs\">JSON:API</a> and <a href=\":rest-docs\">RESTful Web Services</a> modules serve similar purposes. <a href=\":comparison\">Read the comparison of the RESTFul Web Services and JSON:API modules</a> to determine the best choice for your site.", &[(":jsonapi-docs", Value::str("https://www.drupal.org/docs/8/modules/json-api")), (":rest-docs", Value::str("https://www.drupal.org/docs/8/core/modules/rest")), (":comparison", Value::str("https://www.drupal.org/docs/8/modules/jsonapi/jsonapi-vs-cores-rest-module"))])));
    o.push_str(&el("dd", &t("Some multilingual features currently do not work well with JSON:API. See the <a href=\":jsonapi-docs\">JSON:API multilingual support documentation</a> for more information on the current status of multilingual support.", &[(":jsonapi-docs", Value::str("https://www.drupal.org/docs/8/modules/jsonapi/translations"))])));
    o.push_str(&el("dd", &t("Revision support is currently read-only and only for the \"Content\" and \"Media\" entity types in JSON:API. See the <a href=\":jsonapi-docs\">JSON:API revision support documentation</a> for more information on the current status of revision support.", &[(":jsonapi-docs", Value::str("https://www.drupal.org/docs/8/modules/jsonapi/revisions"))])));
    o.push_str("</dl>");
    o
}
