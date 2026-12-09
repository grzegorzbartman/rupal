//! `SerializationHooks::help()`. On
//! Rupal's themes the last paragraph, which only links the drupal.org
//! documentation, is left out.

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `SerializationHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.serialization" => Some(page(
            &|p| args.url(p),
            args.module_exists("rest"),
            args.rupal_theme(),
        )),
        _ => None,
    })
}

/// The text of `help.page.serialization`; `url` makes the URL of an
/// internal path, `rest` is `moduleExists('rest')`, `rupal_theme` leaves out
/// the documentation paragraph.
#[must_use]
pub fn page(url: &dyn Fn(&str) -> String, rest: bool, rupal_theme: bool) -> String {
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{}</p>", t(
        "The Serialization module provides a service for serializing and deserializing data to and from formats such as JSON and XML.",
        &[],
    )));
    o.push_str(&format!("<p>{}</p>", t(
        "Serialization is the process of converting data structures like arrays and objects into a string. This allows the data to be represented in a way that is easy to exchange and store (for example, for transmission over the Internet or for storage in a local file system). These representations can then be deserialized to get back to the original data structures.",
        &[],
    )));
    o.push_str(&format!("<p>{}</p>", t(
        "The serializer splits this process into two parts. Normalization converts an object to a normalized array structure. Encoding takes that array and converts it to a string.",
        &[],
    )));
    let rest_help = if rest {
        url("/admin/help/rest")
    } else {
        "#".to_owned()
    };
    o.push_str(&format!("<p>{}</p>", t(
        "This module does not have a user interface. It is used by other modules which need to serialize data, such as <a href=\":rest\">REST</a>.",
        &[(":rest", Value::str(&rest_help))],
    )));
    if !rupal_theme {
        o.push_str(&format!("<p>{}</p>", t(
            "For more information, see the <a href=\":doc_url\">online documentation for the Serialization module</a>.",
            &[(":doc_url", Value::str("https://www.drupal.org/documentation/modules/serialization"))],
        )));
    }
    o
}
