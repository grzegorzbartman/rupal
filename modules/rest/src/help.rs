//! `RestHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, help_url_if, t};
use rupal_php_compat::Value;

/// `RestHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.rest" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.rest`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The RESTful Web Services module provides a framework for exposing REST resources on your site. It provides support for content entity types such as the main site content, comments, content blocks, taxonomy terms, and user accounts, etc. (see the <a href=\":field\">Field module help page</a> for more information about entities). REST support for content items of the Node module is installed by default, and support for other types of content entities can be enabled. Other modules may add support for other types of REST resources. For more information, see the <a href=\":rest\">online documentation for the RESTful Web Services module</a>.", &[(":rest", Value::str("https://www.drupal.org/documentation/modules/rest")), (":field", help_url_if(env, "field"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Installing supporting modules", &[])));
    o.push_str(&el("dd", &t("In order to use REST on a website, you need to install modules that provide serialization and authentication services. You can use the Core module <a href=\":serialization\">serialization</a> for serialization and <a href=\":basic_auth\">HTTP Basic Authentication</a> for authentication, or install a contributed or custom module.", &[(":serialization", if env.module_exists("serialization") { help_url(env, "serialization") } else { Value::str(if env.rupal_theme() { "#" } else { "https://www.drupal.org/docs/8/core/modules/serialization/overview" }) }), (":basic_auth", if env.module_exists("basic_auth") { help_url(env, "basic_auth") } else { Value::str(if env.rupal_theme() { "#" } else { "https://www.drupal.org/docs/8/core/modules/basic_auth/overview" }) })])));
    o.push_str(&el(
        "dt",
        &t("Enabling REST support for an entity type", &[]),
    ));
    o.push_str(&el("dd", &t("REST support for content types (provided by the <a href=\":node\">Node</a> module) is enabled by default. To enable support for other content entity types, you can use a <a href=\":config\" target=\"blank\">process based on configuration editing</a> or the contributed <a href=\":restui\">REST UI module</a>.", &[(":node", help_url_if(env, "node")), (":config", Value::str("https://www.drupal.org/documentation/modules/rest")), (":restui", Value::str("https://www.drupal.org/project/restui"))])));
    o.push_str(&el("dd", &t("You will also need to grant anonymous users permission to perform each of the REST operations you want to be available, and set up authentication properly to authorize web requests.", &[])));
    o.push_str(&el("dt", &t("General", &[])));
    o.push_str(&el("dd", &t("The <a href=\":rest-docs\">RESTful Web Services</a> and <a href=\":jsonapi-docs\">JSON:API</a> modules serve similar purposes. <a href=\":comparison\">Read the comparison of the RESTFul Web Services and JSON:API modules</a> to determine the best choice for your site.", &[(":rest-docs", Value::str("https://www.drupal.org/docs/8/core/modules/rest")), (":jsonapi-docs", Value::str("https://www.drupal.org/docs/8/modules/json-api")), (":comparison", Value::str("https://www.drupal.org/docs/8/modules/jsonapi/jsonapi-vs-cores-rest-module"))])));
    o.push_str("</dl>");
    o
}
