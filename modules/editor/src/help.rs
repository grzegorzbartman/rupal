//! `EditorHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// `EditorHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.editor" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.editor`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Text Editor module provides a framework that other modules (such as <a href=\":ckeditor5\">CKEditor5 module</a>) can use to provide toolbars and other functionality that allow users to format text more easily than typing HTML tags directly. For more information, see the <a href=\":documentation\">online documentation for the Text Editor module</a>.", &[(":documentation", Value::str("https://www.drupal.org/documentation/modules/editor")), (":ckeditor5", help_url_if(env, "ckeditor5"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Installing text editors", &[])));
    o.push_str(&el("dd", &t("The Text Editor module provides a framework for managing editors. To use it, you also need to install a text editor. This can either be the core <a href=\":ckeditor5\">CKEditor5 module</a>, which can be installed on the <a href=\":extend\">Extend page</a>, or a contributed module for any other text editor. When installing a contributed text editor module, be sure to check the installation instructions, because you will most likely need to download an external library as well as the Drupal module.", &[(":ckeditor5", help_url_if(env, "ckeditor5")), (":extend", url_value(env, "/admin/modules"))])));
    o.push_str(&el(
        "dt",
        &t("Enabling a text editor for a text format", &[]),
    ));
    o.push_str(&el("dd", &t("On the <a href=\":formats\">Text formats and editors page</a> you can see which text editor is associated with each text format. You can change this by clicking on the <em>Configure</em> link, and then choosing a text editor or <em>none</em> from the <em>Text editor</em> drop-down list. The text editor will then be displayed with any text field for which this text format is chosen.", &[(":formats", url_value(env, "/admin/config/content/formats"))])));
    o.push_str(&el("dt", &t("Configuring a text editor", &[])));
    o.push_str(&el("dd", &t("Once a text editor is associated with a text format, you can configure it by clicking on the <em>Configure</em> link for this format. Depending on the specific text editor, you can configure it for example by adding buttons to its toolbar. Typically these buttons provide formatting or editing tools, and they often insert HTML tags into the field source. For details, see the help page of the specific text editor.", &[])));
    o.push_str(&el(
        "dt",
        &t("Using different text editors and formats", &[]),
    ));
    o.push_str(&el("dd", &t("If you change the text format on a text field, the text editor will change as well because the text editor configuration is associated with the individual text format. This allows the use of the same text editor with different options for different text formats. It also allows users to choose between text formats with different text editors if they are installed.", &[])));
    o.push_str("</dl>");
    o
}
