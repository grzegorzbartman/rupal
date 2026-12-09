//! `FileHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{
    Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, help_url_if, t, url_value,
};
use rupal_php_compat::Value;

/// `FileHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.file" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.file`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The File module allows you to create fields that contain files. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":file_documentation\">online documentation for the File module</a>.", &[(":field", help_url(env, "field")), (":field_ui", help_url_if(env, "field_ui")), (":file_documentation", Value::str("https://www.drupal.org/documentation/modules/file"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Managing and displaying file fields", &[])));
    o.push_str(&el("dd", &t("The <em>settings</em> and the <em>display</em> of the file field can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.", &[(":field_ui", help_url_if(env, "field_ui"))])));
    o.push_str(&el("dt", &t("Allowing file extensions", &[])));
    o.push_str(&el("dd", &t("In the field settings, you can define the allowed file extensions (for example <em>pdf docx psd</em>) for the files that will be uploaded with the file field.", &[])));
    o.push_str(&el("dt", &t("Storing files", &[])));
    o.push_str(&el("dd", &t("Uploaded files can either be stored as <em>public</em> or <em>private</em>, depending on the <a href=\":file-system\">File system settings</a>. For more information, see the <a href=\":system-help\">System module help page</a>.", &[(":file-system", url_value(env, "/admin/config/media/file-system")), (":system-help", help_url(env, "system"))])));
    o.push_str(&el("dt", &t("Restricting the maximum file size", &[])));
    o.push_str(&el("dd", &t("The maximum file size that users can upload is limited by PHP settings of the server, but you can restrict by entering the desired value as the <em>Maximum upload size</em> setting. The maximum file size is automatically displayed to users in the help text of the file field.", &[])));
    o.push_str(&format!(
        "<dt>{}<dt>",
        t("Displaying files and descriptions", &[])
    ));
    o.push_str(&el("dd", &t("In the field settings, you can allow users to toggle whether individual files are displayed. In the display settings, you can then choose one of the following formats: <ul><li><em>Generic file</em> displays links to the files and adds icons that symbolize the file extensions. If <em>descriptions</em> are enabled and have been submitted, then the description is displayed instead of the file name.</li><li><em>URL to file</em> displays the full path to the file as plain text.</li><li><em>Table of files</em> lists links to the files and the file sizes in a table.</li><li><em>RSS enclosure</em> only displays the first file, and only in a RSS feed, formatted according to the RSS 2.0 syntax for enclosures.</li></ul> A file can still be linked to directly by its URI even if it is not displayed.", &[])));
    o.push_str("</dl>");
    o
}
