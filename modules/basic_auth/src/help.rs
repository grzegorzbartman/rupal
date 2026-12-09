//! `BasicAuthHooks::help()`. On Rupal's
//! themes the text names Rupal's cookie-based authentication and leaves out
//! the documentation sentence (the wording table of
//! `rupal_string_translation::wording`).

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `BasicAuthHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.basic_auth" => Some(page(&|p| args.url(p), args.module_exists("rest"))),
        _ => None,
    })
}

/// The text of `help.page.basic_auth`; `url` makes the URL of an internal
/// path, `rest` is `moduleExists('rest')`.
#[must_use]
pub fn page(url: &dyn Fn(&str) -> String, rest: bool) -> String {
    let rest_help = if rest {
        url("/admin/help/rest")
    } else {
        "#".to_owned()
    };
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{}</p>", t(
        "The HTTP Basic Authentication module supplies an <a href=\"http://en.wikipedia.org/wiki/Basic_access_authentication\">HTTP Basic authentication</a> provider for web service requests. This authentication provider authenticates requests using the HTTP Basic Authentication username and password, as an alternative to using Drupal's standard cookie-based authentication system. It is only useful if your site provides web services configured to use this type of authentication (for instance, the <a href=\":rest_help\">RESTful Web Services module</a>). For more information, see the <a href=\":hba_do\">online documentation for the HTTP Basic Authentication module</a>.",
        &[
            (":hba_do", Value::str("https://www.drupal.org/documentation/modules/basic_auth")),
            (":rest_help", Value::str(&rest_help)),
        ],
    )));
    o
}
