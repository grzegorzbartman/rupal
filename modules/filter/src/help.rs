//! The text of `help.page.filter` (`FilterHooks::help()`; the hook is `admin::help`): PHP's source strings
//! through `t()`; on Rupal's themes the wording table leaves out the
//! drupal.org documentation sentence.

use rupal_page::help::{HelpEnv, el, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// The text of `help.page.filter`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Filter module allows administrators to configure text formats. Text formats change how HTML tags and other text will be <em>processed and displayed</em> in the site. They are used to transform text, and also help to defend your website against potentially damaging input from malicious users. Visual text editors can be associated with text formats by using the <a href=\":editor_help\">Text Editor module</a>. For more information, see the <a href=\":filter_do\">online documentation for the Filter module</a>.", &[(":filter_do", Value::str("https://www.drupal.org/documentation/modules/filter/")), (":editor_help", help_url_if(env, "editor"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Managing text formats", &[])));
    o.push_str(&el("dd", &t("You can create and edit text formats on the <a href=\":formats\">Text formats page</a> (if the Text Editor module is installed, this page is named Text formats and editors). One text format is included by default: Plain text (which removes all HTML tags). Additional text formats may be created during installation. You can create a text format by clicking \"<a href=\":add_format\">Add text format</a>\".", &[(":formats", url_value(env, "/admin/config/content/formats")), (":add_format", url_value(env, "/admin/config/content/formats/add"))])));
    o.push_str(&el("dt", &t("Assigning roles to text formats", &[])));
    o.push_str(&el("dd", &t("You can define which users will be able to use each text format by selecting roles. To ensure security, anonymous and untrusted users should only have access to text formats that restrict them to either plain text or a safe set of HTML tags. This is because HTML tags can allow embedding malicious links or scripts in text. More trusted registered users may be granted permission to use less restrictive text formats in order to create rich text. <strong>Improper text format configuration is a security risk.</strong>", &[])));
    o.push_str(&el("dt", &t("Selecting filters", &[])));
    o.push_str(&el("dd", &t("Each text format uses filters that add, remove, or transform elements within user-entered text. For example, one filter removes unapproved HTML tags, while another transforms URLs into clickable links. Filters are applied in a specific order. They do not change the <em>stored</em> content: they define how it is processed and displayed.", &[])));
    o.push_str(&el("dd", &t("Each filter can have additional configuration options. For example, for the \"Limit allowed HTML tags\" filter you need to define the list of HTML tags that the filter leaves in the text.", &[])));
    o.push_str(&el("dt", &t("Using text fields with text formats", &[])));
    o.push_str(&el("dd", &t("Text fields that allow text formats are those with \"formatted\" in the description. These are <em>Text (formatted, long, with summary)</em>, <em>Text (formatted)</em>, and <em>Text (formatted, long)</em>. You cannot change the type of field once a field has been created.", &[])));
    o.push_str(&el("dt", &t("Choosing a text format", &[])));
    o.push_str(&el("dd", &t("When creating or editing data in a field that has text formats enabled, users can select the format under the field from the Text format select list.", &[])));
    o.push_str("</dl>");
    o
}
